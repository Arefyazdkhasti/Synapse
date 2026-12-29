mod adapters;
mod application;
mod commands;
mod domain;
mod infrastructure;

use commands::AppState;
use infrastructure::db::init_db;
use infrastructure::process_manager::ProcessManager;
use infrastructure::repositories::Repository;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let app_data = app
                .path()
                .app_data_dir()
                .expect("failed to resolve macOS app data directory");
            let db_path = app_data.join("synapse.db");

            let repo = tauri::async_runtime::block_on(async move {
                let pool = init_db(&db_path)
                    .await
                    .expect("failed to initialize SQLite database");
                let repo = Repository::new(pool);
                let _ = repo.recover_stale_executions().await;
                repo
            });

            app.manage(AppState {
                repo,
                process_manager: ProcessManager::new(),
                model_cache: tokio::sync::RwLock::new(std::collections::HashMap::new()),
            });

            if let Some(mini_win) = app.get_webview_window("mini") {
                commands::configure_mini_macos_window(&mini_win, false);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap_app,
            commands::create_workspace,
            commands::delete_workspace,
            commands::list_workspace_files,
            commands::probe_agents,
            commands::list_agent_models,
            commands::list_all_agent_models,
            commands::update_agent_config,
            commands::list_conversations,
            commands::create_conversation,
            commands::rename_conversation,
            commands::delete_conversation,
            commands::get_conversation_detail,
            commands::send_message,
            commands::recommend_route,
            commands::cancel_conversation_executions,
            commands::approve_delegation,
            commands::reject_delegation,
            commands::resolve_command_approval,
            commands::get_live_status,
            commands::toggle_mini_window,
            commands::hide_mini_window,
            commands::focus_main_window,
            commands::send_test_notification,
            commands::open_in_editor,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::adapters::{get_adapter, AgentTurnRequest, NormalizedAgentEvent};
    use super::application::{context_builder, orchestrator};
    use super::domain::{ActorKind, AgentProvider, AgentStatus, DelegationStatus, ExecutionScope};
    use super::infrastructure::db::init_db;
    use super::infrastructure::repositories::Repository;
    use serde_json::json;
    use std::path::PathBuf;
    use tokio::sync::mpsc;
    use tokio_util::sync::CancellationToken;

    #[test]
    fn route_parser_handles_slash_commands_and_default() {
        let (target, body) = orchestrator::parse_route_from_input("/codex Check router", Some(AgentProvider::Gemini));
        assert!(matches!(target, orchestrator::RouteTarget::Single(AgentProvider::Codex)));
        assert_eq!(body, "Check router");

        let (target_oc, body_oc) = orchestrator::parse_route_from_input("/opencode Refactor module", None);
        assert!(matches!(target_oc, orchestrator::RouteTarget::Single(AgentProvider::Opencode)));
        assert_eq!(body_oc, "Refactor module");

        let (target_gk, body_gk) = orchestrator::parse_route_from_input("/grok Audit auth", None);
        assert!(matches!(target_gk, orchestrator::RouteTarget::Single(AgentProvider::Grok)));
        assert_eq!(body_gk, "Audit auth");

        let (target_cur, body_cur) = orchestrator::parse_route_from_input("/cursor Review diff", None);
        assert!(matches!(target_cur, orchestrator::RouteTarget::Single(AgentProvider::Cursor)));
        assert_eq!(body_cur, "Review diff");

        let (target2, body2) = orchestrator::parse_route_from_input("Plain message", Some(AgentProvider::Claude));
        assert!(matches!(target2, orchestrator::RouteTarget::Single(AgentProvider::Claude)));
        assert_eq!(body2, "Plain message");

        let (target3, body3) = orchestrator::parse_route_from_input("/all Compare options", None);
        assert!(matches!(target3, orchestrator::RouteTarget::AllAvailable));
        assert_eq!(body3, "Compare options");

        let (target_auto, body_auto) = orchestrator::parse_route_from_input("/auto Pick best model for this fix", Some(AgentProvider::Gemini));
        assert!(matches!(target_auto, orchestrator::RouteTarget::Auto));
        assert_eq!(body_auto, "Pick best model for this fix");
    }

    #[tokio::test]
    async fn sqlite_persistence_delegation_and_recovery_work() {
        let temp_dir = std::env::temp_dir().join(format!("synapse_test_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let db_path = temp_dir.join("test.db");

        let pool = init_db(&db_path).await.unwrap();
        let repo = Repository::new(pool);

        // Workspace + conversation + events
        let ws = repo
            .create_or_get_workspace("TestRepo", &temp_dir.to_string_lossy(), Some("Rust"))
            .await
            .unwrap();
        let conv = repo
            .create_conversation(Some(&ws.id), "Architecture Review")
            .await
            .unwrap();

        let e1 = repo
            .append_event(&conv.id, "message.created", ActorKind::User, "user", None, json!({"content": "hi"}))
            .await
            .unwrap();
        let e2 = repo
            .append_event(&conv.id, "agent.message.completed", ActorKind::Agent, "gemini", Some("exec_1"), json!({"content": "hello"}))
            .await
            .unwrap();
        assert_eq!(e1.seq, 1);
        assert_eq!(e2.seq, 2);

        // Native session persistence
        repo.upsert_native_session(&conv.id, AgentProvider::Gemini, "gem_123456")
            .await
            .unwrap();
        let ns = repo.get_native_session(&conv.id, AgentProvider::Gemini).await.unwrap().unwrap();
        assert_eq!(ns.native_session_id, "gem_123456");

        // Context snapshot + workspace path traversal protection
        let safe_file = temp_dir.join("safe.txt");
        std::fs::write(&safe_file, "safe content").unwrap();
        let built = context_builder::build_context_snapshot(
            &repo,
            &conv.id,
            Some(&ws),
            AgentProvider::Codex,
            "Review safe.txt",
            &["safe.txt".to_string(), "../../etc/passwd".to_string()],
            &[AgentProvider::Gemini, AgentProvider::Codex],
            None,
            false,
        )
        .await
        .unwrap();
        assert_eq!(built.snapshot.selected_files, vec!["safe.txt"]);
        assert!(!built.snapshot.compiled_prompt.contains("root:x:0:0"));

        // Delegation + stale execution recovery on restart
        repo.create_execution("exec_stale", &conv.id, AgentProvider::Codex, None, None, None)
            .await
            .unwrap();
        let del = repo
            .create_delegation(
                &conv.id,
                "exec_1",
                AgentProvider::Gemini,
                AgentProvider::Codex,
                "Review router",
                "Need second opinion",
                Some(&built.snapshot.id),
                ExecutionScope::ReadOnly,
            )
            .await
            .unwrap();
        assert_eq!(del.status, DelegationStatus::Pending);

        repo.recover_stale_executions().await.unwrap();
        repo.record_agent_usage(&conv.id, AgentProvider::Gemini, 1200, 300, 1500, Some(1_048_576), None)
            .await
            .unwrap();
        repo.record_agent_usage(&conv.id, AgentProvider::Codex, 500, 500, 1000, Some(475_000), Some(12.0))
            .await
            .unwrap();
        let detail = repo.get_conversation_detail(&conv.id).await.unwrap().unwrap();
        assert!(detail.active_executions.is_empty());
        assert_eq!(detail.events.len(), 2);
        assert_eq!(detail.usage_stats.len(), 2);
        assert_eq!(detail.usage_stats[0].total_tokens, 1500);
        assert_eq!(detail.usage_stats[1].quota_used_percent, Some(12.0));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn real_cli_probe_detects_installed_tools() {
        let gemini = get_adapter(AgentProvider::Gemini).probe(None).await;
        let codex = get_adapter(AgentProvider::Codex).probe(None).await;
        let claude = get_adapter(AgentProvider::Claude).probe(None).await;
        let grok = get_adapter(AgentProvider::Grok).probe(None).await;
        let cursor = get_adapter(AgentProvider::Cursor).probe(None).await;
        let _opencode = get_adapter(AgentProvider::Opencode).probe(None).await;

        if std::env::var_os("CI").is_none() {
            assert_ne!(gemini.status, AgentStatus::NotInstalled);
            assert_ne!(codex.status, AgentStatus::NotInstalled);
            assert_ne!(claude.status, AgentStatus::NotInstalled);
            assert_ne!(grok.status, AgentStatus::NotInstalled);
            assert_ne!(cursor.status, AgentStatus::NotInstalled);
            // Claude on this machine is installed & unauthenticated -> AuthenticationRequired
            if claude.authenticated == Some(false) {
                assert_eq!(claude.status, AgentStatus::AuthenticationRequired);
            }
        }
    }

    #[tokio::test]
    async fn agent_enable_disable_toggle_persists() {
        use super::application::agent_service;
        use super::infrastructure::process_manager::ProcessManager;

        let temp_dir = std::env::temp_dir().join(format!("synapse_toggle_{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let pool = init_db(&temp_dir.join("toggle.db")).await.unwrap();
        let repo = Repository::new(pool);
        let pm = ProcessManager::new();

        let after_disable = agent_service::update_agent_config_and_probe(
            &repo,
            &pm,
            AgentProvider::Grok,
            None,
            None,
            false,
        )
        .await
        .unwrap();
        let grok_disabled = after_disable.iter().find(|a| a.id == AgentProvider::Grok).unwrap();
        assert!(!grok_disabled.enabled);
        assert_eq!(grok_disabled.status, AgentStatus::Unavailable);

        let after_enable = agent_service::update_agent_config_and_probe(
            &repo,
            &pm,
            AgentProvider::Grok,
            None,
            None,
            true,
        )
        .await
        .unwrap();
        let grok_enabled = after_enable.iter().find(|a| a.id == AgentProvider::Grok).unwrap();
        assert!(grok_enabled.enabled);
        if std::env::var_os("CI").is_none() {
            assert_ne!(grok_enabled.status, AgentStatus::NotInstalled);
        }

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[tokio::test]
    async fn real_gemini_and_codex_stream_and_cancel() {
        let gemini_probe = get_adapter(AgentProvider::Gemini).probe(None).await;
        let codex_probe = get_adapter(AgentProvider::Codex).probe(None).await;

        if gemini_probe.status == AgentStatus::Available {
            let exe = PathBuf::from(gemini_probe.executable_path.unwrap());
            let (tx, mut rx) = mpsc::channel(64);
            let res = tokio::time::timeout(
                std::time::Duration::from_secs(45),
                get_adapter(AgentProvider::Gemini).execute_turn(
                    AgentTurnRequest {
                        executable_path: exe.clone(),
                        workspace_root: None,
                        native_session_id: None,
                        prompt: "Reply with the exact single word: SYNAPSE_GEMINI_OK".to_string(),
                        permission_scope: ExecutionScope::ReadOnly,
                        model_override: Some("gemini-2.5-flash".to_string()),
                    },
                    CancellationToken::new(),
                    tx,
                ),
            )
            .await
            .expect("Gemini turn timed out after 45s");

            match res {
                Ok(outcome) => {
                    assert!(!outcome.final_text.trim().is_empty());
                    assert!(outcome.native_session_id.is_some());
                    let mut saw_delta = false;
                    while let Ok(ev) = rx.try_recv() {
                        if matches!(ev, NormalizedAgentEvent::TextDelta { .. }) {
                            saw_delta = true;
                        }
                    }
                    assert!(saw_delta);
                }
                Err(err) => {
                    let msg = err.to_string();
                    assert!(
                        msg.contains("quota")
                            || msg.contains("eligible")
                            || msg.contains("location"),
                        "Unexpected Gemini failure: {msg}"
                    );
                }
            }

            // Test cancellation on Gemini subprocess
            let (tx_c, _rx_c) = mpsc::channel(16);
            let token = CancellationToken::new();
            let token_clone = token.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                token_clone.cancel();
            });
            let cancelled = get_adapter(AgentProvider::Gemini)
                .execute_turn(
                    AgentTurnRequest {
                        executable_path: exe,
                        workspace_root: None,
                        native_session_id: None,
                        prompt: "Write a very long 2000 word essay.".to_string(),
                        permission_scope: ExecutionScope::ReadOnly,
                        model_override: None,
                    },
                    token,
                    tx_c,
                )
                .await;
            assert!(cancelled.is_err());
        }

        if codex_probe.status == AgentStatus::Available {
            let exe = PathBuf::from(codex_probe.executable_path.unwrap());
            let (tx, _rx) = mpsc::channel(64);
            let res = get_adapter(AgentProvider::Codex)
                .execute_turn(
                    AgentTurnRequest {
                        executable_path: exe,
                        workspace_root: None,
                        native_session_id: None,
                        prompt: "Reply with the exact single word: SYNAPSE_CODEX_OK".to_string(),
                        permission_scope: ExecutionScope::ReadOnly,
                        model_override: None,
                    },
                    CancellationToken::new(),
                    tx,
                )
                .await;
            match res {
                Ok(outcome) => {
                    assert!(!outcome.final_text.trim().is_empty());
                    assert!(outcome.native_session_id.is_some());
                }
                Err(err) => {
                    // If user's ~/.codex/config.toml specifies an unsupported model, ensure error message is surfaced clearly
                    let msg = err.to_string();
                    assert!(
                        msg.contains("not supported") || msg.contains("model"),
                        "Unexpected Codex failure: {msg}"
                    );
                }
            }
        }
    }
}
