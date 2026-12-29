use crate::adapters::{get_adapter, AdapterError, AgentTurnRequest, NormalizedAgentEvent, ToolStatus};
use crate::application::{agent_service, context_builder, router_engine};
use crate::domain::{
    ActorKind, AgentInfo, AgentModelOption, AgentProvider, AgentStatus, CanonicalEvent,
    CommandApprovalDecision, CommandApprovalRequest, CommandApprovalStatus, ContextSnapshot,
    DelegationRequest, DelegationStatus, ExecutionScope, RouteRecommendation, Workspace,
};
use crate::infrastructure::notifications;
use crate::infrastructure::process_manager::ProcessManager;
use crate::infrastructure::repositories::Repository;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager, UserAttentionType};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionNeededEvent {
    pub delegation_id: String,
    pub conversation_id: String,
    pub source_agent: AgentProvider,
    pub target_agent: AgentProvider,
    pub reason: String,
    pub task_description: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamDeltaEvent {
    pub conversation_id: String,
    pub execution_id: String,
    pub agent_id: AgentProvider,
    pub delta: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolActivityEvent {
    pub conversation_id: String,
    pub execution_id: String,
    pub agent_id: AgentProvider,
    pub tool_name: String,
    pub summary: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionStateChangedEvent {
    pub conversation_id: String,
    pub execution_id: String,
    pub agent_id: AgentProvider,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingDecisionEvent {
    pub conversation_id: String,
    pub stage: String,
    pub agent_id: Option<AgentProvider>,
    pub agent_name: Option<String>,
    pub model_id: Option<String>,
    pub model_display_name: Option<String>,
    pub reason: Option<String>,
    pub source: Option<String>,
}

pub enum RouteTarget {
    Single(AgentProvider),
    Auto,
    AllAvailable,
}

#[derive(Debug, Clone, Default)]
pub struct SendMessageOptions {
    pub auto_route: bool,
    pub model_override: Option<String>,
    pub use_ai_router: bool,
    pub model_cache: HashMap<AgentProvider, Vec<AgentModelOption>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnRoutingMeta {
    pub auto_routed: bool,
    pub model_id: String,
    pub model_display_name: String,
    pub reason: String,
    pub cost_comparison: String,
    pub source: String,
}

pub fn parse_route_from_input(raw_input: &str, selected_agent: Option<AgentProvider>) -> (RouteTarget, String) {
    let trimmed = raw_input.trim();
    if let Some(rest) = strip_command_prefix(trimmed, "/auto") {
        return (RouteTarget::Auto, rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/gemini") {
        return (RouteTarget::Single(AgentProvider::Gemini), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/codex") {
        return (RouteTarget::Single(AgentProvider::Codex), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/claude") {
        return (RouteTarget::Single(AgentProvider::Claude), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/opencode") {
        return (RouteTarget::Single(AgentProvider::Opencode), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/grok") {
        return (RouteTarget::Single(AgentProvider::Grok), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/cursor") {
        return (RouteTarget::Single(AgentProvider::Cursor), rest);
    }
    if let Some(rest) = strip_command_prefix(trimmed, "/all") {
        return (RouteTarget::AllAvailable, rest);
    }

    match selected_agent {
        Some(agent) => (RouteTarget::Single(agent), trimmed.to_string()),
        None => (RouteTarget::Single(AgentProvider::Gemini), trimmed.to_string()),
    }
}

fn strip_command_prefix(input: &str, cmd: &str) -> Option<String> {
    if input.eq_ignore_ascii_case(cmd) {
        return Some(String::new());
    }
    let lower = input.to_lowercase();
    if lower.starts_with(&format!("{cmd} ")) || lower.starts_with(&format!("{cmd}\n")) {
        return Some(input[cmd.len()..].trim().to_string());
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub async fn send_user_message(
    app: AppHandle,
    repo: Repository,
    process_manager: ProcessManager,
    conversation_id: String,
    raw_content: String,
    selected_agent: Option<AgentProvider>,
    selected_files: Vec<String>,
    execution_scope: Option<ExecutionScope>,
    options: SendMessageOptions,
) -> Result<(), String> {
    let (parsed_target, prompt_body) = parse_route_from_input(&raw_content, selected_agent);
    if prompt_body.trim().is_empty() {
        return Err("Message cannot be empty.".to_string());
    }

    let summary = repo
        .get_conversation_summary(&conversation_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Conversation not found.".to_string())?;

    let workspace = if let Some(ref ws_id) = summary.workspace_id {
        repo.get_workspace(ws_id).await.map_err(|e| e.to_string())?
    } else {
        None
    };

    let agents = agent_service::probe_all_agents(&repo, &process_manager).await?;
    let scope = execution_scope.unwrap_or(ExecutionScope::WorkspaceWrite);

    // Explicit slash command other than plain prompt overrides auto_route toggle;
    // otherwise Composer's auto_route flag enables Auto routing.
    let explicit_slash = raw_content.trim_start().starts_with('/');
    let route_target = if matches!(parsed_target, RouteTarget::Auto)
        || (options.auto_route && !explicit_slash)
    {
        RouteTarget::Auto
    } else {
        parsed_target
    };

    let mut auto_recommendation: Option<RouteRecommendation> = None;

    // Validate target availability before persisting the user message
    let pre_targets: Option<Vec<AgentInfo>> = match route_target {
        RouteTarget::Single(provider) => {
            let mut info = agents
                .iter()
                .find(|a| a.id == provider)
                .cloned()
                .ok_or_else(|| format!("Agent {} not found.", provider.display_name()))?;
            if !info.enabled {
                return Err(format!("{} is disabled in Settings.", info.display_name));
            }
            if info.status != AgentStatus::Available {
                let reason = info
                    .status_message
                    .unwrap_or_else(|| "Agent is unavailable.".to_string());
                return Err(format!("{} is not ready: {}", info.display_name, reason));
            }
            if let Some(ref model_ovr) = options.model_override {
                let trimmed_model = model_ovr.trim();
                if !trimmed_model.is_empty() {
                    info.default_model = Some(trimmed_model.to_string());
                }
            }
            Some(vec![info])
        }
        RouteTarget::Auto => {
            if !agents
                .iter()
                .any(|a| a.enabled && a.status == AgentStatus::Available)
            {
                return Err("No active and ready CLI agents found.".to_string());
            }
            None
        }
        RouteTarget::AllAvailable => {
            let available: Vec<AgentInfo> = agents
                .iter()
                .filter(|a| a.enabled && a.status == AgentStatus::Available)
                .cloned()
                .collect();
            if available.is_empty() {
                return Err("No active and ready CLI agents found.".to_string());
            }
            Some(available)
        }
    };

    let connected_peers: Vec<AgentProvider> = agents
        .iter()
        .filter(|a| a.enabled && (a.status == AgentStatus::Available || a.status == AgentStatus::Running))
        .map(|a| a.id)
        .collect();

    // Auto-title conversation if it is still the default title and this is the first user message
    let existing_events = repo.list_events(&conversation_id).await.map_err(|e| e.to_string())?;
    if !existing_events.iter().any(|e| e.event_type == "message.created")
        && summary.title == "New Conversation"
    {
        let auto_title: String = prompt_body.chars().take(42).collect();
        let _ = repo.rename_conversation(&conversation_id, &auto_title).await;
    }

    let initial_routing_meta = options.model_override.as_ref().and_then(|m| {
        let clean = m.trim();
        if clean.is_empty() {
            None
        } else {
            Some(TurnRoutingMeta {
                auto_routed: false,
                model_id: clean.to_string(),
                model_display_name: clean.to_string(),
                reason: "Selected via Synapse Route Advisor".to_string(),
                cost_comparison: String::new(),
                source: "advisor".to_string(),
            })
        }
    });

    // Emit the user's message immediately so Auto routing decision status renders right below it
    let routed_to_labels: Vec<&str> = match &pre_targets {
        Some(list) => list.iter().map(|t| t.id.as_str()).collect(),
        None => vec!["auto"],
    };

    let user_evt = repo
        .append_event(
            &conversation_id,
            "message.created",
            ActorKind::User,
            "user",
            None,
            json!({
                "content": raw_content,
                "promptBody": prompt_body,
                "selectedFiles": selected_files,
                "routedTo": routed_to_labels,
                "routingMeta": initial_routing_meta,
            }),
        )
        .await
        .map_err(|e| e.to_string())?;
    emit_event(&app, &user_evt);

    let targets: Vec<AgentInfo> = match pre_targets {
        Some(list) => list,
        None => {
            let _ = app.emit(
                "synapse://routing-decision",
                RoutingDecisionEvent {
                    conversation_id: conversation_id.clone(),
                    stage: "analyzing".to_string(),
                    agent_id: None,
                    agent_name: None,
                    model_id: None,
                    model_display_name: None,
                    reason: None,
                    source: None,
                },
            );

            let rec = router_engine::recommend_route(
                &prompt_body,
                &agents,
                &options.model_cache,
                selected_agent,
                &selected_files,
                scope,
                options.use_ai_router,
            )
            .await?;

            let _ = app.emit(
                "synapse://routing-decision",
                RoutingDecisionEvent {
                    conversation_id: conversation_id.clone(),
                    stage: "selected".to_string(),
                    agent_id: Some(rec.agent_id),
                    agent_name: Some(rec.agent_name.clone()),
                    model_id: Some(rec.model_id.clone()),
                    model_display_name: Some(rec.model_display_name.clone()),
                    reason: Some(rec.reason.clone()),
                    source: Some(rec.source.clone()),
                },
            );

            let mut info = agents
                .iter()
                .find(|a| a.id == rec.agent_id)
                .cloned()
                .ok_or_else(|| format!("Agent {} not found.", rec.agent_name))?;
            info.default_model = Some(rec.model_id.clone());
            auto_recommendation = Some(rec);
            vec![info]
        }
    };

    let routing_meta = auto_recommendation
        .as_ref()
        .map(|rec| TurnRoutingMeta {
            auto_routed: true,
            model_id: rec.model_id.clone(),
            model_display_name: rec.model_display_name.clone(),
            reason: rec.reason.clone(),
            cost_comparison: rec.cost_comparison.clone(),
            source: rec.source.clone(),
        })
        .or(initial_routing_meta);

    for target in targets {
        spawn_agent_turn(
            app.clone(),
            repo.clone(),
            process_manager.clone(),
            conversation_id.clone(),
            workspace.clone(),
            target,
            prompt_body.clone(),
            selected_files.clone(),
            connected_peers.clone(),
            scope,
            None,
            routing_meta.clone(),
        );
    }

    Ok(())
}

pub async fn approve_delegation(
    app: AppHandle,
    repo: Repository,
    process_manager: ProcessManager,
    delegation_id: String,
) -> Result<(), String> {
    let del = repo
        .get_delegation(&delegation_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Delegation request not found.".to_string())?;

    if del.status != DelegationStatus::Pending {
        return Err("This delegation request has already been processed.".to_string());
    }

    let agents = agent_service::probe_all_agents(&repo, &process_manager).await?;
    let target_info = agents
        .iter()
        .find(|a| a.id == del.target_agent)
        .cloned()
        .ok_or_else(|| "Target agent not found.".to_string())?;

    if !target_info.enabled {
        return Err(format!("{} is disabled in Settings.", target_info.display_name));
    }

    if target_info.status != AgentStatus::Available {
        let msg = target_info
            .status_message
            .unwrap_or_else(|| "Target agent is not ready.".to_string());
        return Err(format!("{} is not ready: {}", target_info.display_name, msg));
    }

    repo.update_delegation_status(&del.id, DelegationStatus::Approved, None)
        .await
        .map_err(|e| e.to_string())?;

    let approved_evt = repo
        .append_event(
            &del.conversation_id,
            "agent.delegation.approved",
            ActorKind::User,
            "user",
            Some(&del.source_execution_id),
            json!({
                "delegationId": del.id,
                "sourceAgent": del.source_agent,
                "targetAgent": del.target_agent,
                "scope": del.permission_scope
            }),
        )
        .await
        .map_err(|e| e.to_string())?;
    emit_event(&app, &approved_evt);

    let summary = repo
        .get_conversation_summary(&del.conversation_id)
        .await
        .map_err(|e| e.to_string())?;
    let workspace = if let Some(ws_id) = summary.and_then(|s| s.workspace_id) {
        repo.get_workspace(&ws_id).await.map_err(|e| e.to_string())?
    } else {
        None
    };

    let selected_files = if let Some(ref snap_id) = del.context_snapshot_id {
        repo.list_snapshots(&del.conversation_id)
            .await
            .unwrap_or_default()
            .into_iter()
            .find(|s| &s.id == snap_id)
            .map(|s| s.selected_files)
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let connected_peers: Vec<AgentProvider> = agents
        .iter()
        .filter(|a| a.enabled && (a.status == AgentStatus::Available || a.status == AgentStatus::Running))
        .map(|a| a.id)
        .collect();

    spawn_agent_turn(
        app,
        repo,
        process_manager,
        del.conversation_id.clone(),
        workspace,
        target_info,
        del.task_description.clone(),
        selected_files,
        connected_peers,
        del.permission_scope,
        Some(del),
        None,
    );

    Ok(())
}

pub async fn reject_delegation(
    app: AppHandle,
    repo: Repository,
    delegation_id: String,
) -> Result<(), String> {
    let del = repo
        .get_delegation(&delegation_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Delegation request not found.".to_string())?;

    if del.status != DelegationStatus::Pending {
        return Err("This delegation request has already been processed.".to_string());
    }

    repo.update_delegation_status(&del.id, DelegationStatus::Rejected, None)
        .await
        .map_err(|e| e.to_string())?;

    let rejected_evt = repo
        .append_event(
            &del.conversation_id,
            "agent.delegation.rejected",
            ActorKind::User,
            "user",
            Some(&del.source_execution_id),
            json!({
                "delegationId": del.id,
                "sourceAgent": del.source_agent,
                "targetAgent": del.target_agent
            }),
        )
        .await
        .map_err(|e| e.to_string())?;
    emit_event(&app, &rejected_evt);

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn spawn_agent_turn(
    app: AppHandle,
    repo: Repository,
    process_manager: ProcessManager,
    conversation_id: String,
    workspace: Option<Workspace>,
    agent_info: AgentInfo,
    prompt_body: String,
    selected_files: Vec<String>,
    connected_peers: Vec<AgentProvider>,
    scope: ExecutionScope,
    delegation: Option<DelegationRequest>,
    routing_meta: Option<TurnRoutingMeta>,
) {
    tokio::spawn(async move {
        let execution_id = format!("exec_{}", Uuid::new_v4().simple());
        let started_at = Instant::now();

        let Some(exe_str) = agent_info.executable_path.clone() else {
            return;
        };

        let existing_native = repo
            .get_native_session(&conversation_id, agent_info.id)
            .await
            .ok()
            .flatten()
            .map(|s| s.native_session_id);

        let built = match context_builder::build_context_snapshot(
            &repo,
            &conversation_id,
            workspace.as_ref(),
            agent_info.id,
            &prompt_body,
            &selected_files,
            &connected_peers,
            delegation.as_ref(),
            existing_native.is_some(),
        )
        .await
        {
            Ok(b) => b,
            Err(err) => {
                let _ = fail_turn(&app, &repo, &conversation_id, &execution_id, agent_info.id, delegation.as_ref(), &err, "").await;
                return;
            }
        };

        emit_snapshot(&app, &built.snapshot);

        if let Some(ref del) = delegation {
            let _ = repo
                .update_delegation_status(&del.id, DelegationStatus::Running, None)
                .await;
            if let Ok(evt) = repo
                .append_event(
                    &conversation_id,
                    "agent.delegation.started",
                    ActorKind::Agent,
                    agent_info.id.as_str(),
                    Some(&execution_id),
                    json!({
                        "delegationId": del.id,
                        "sourceAgent": del.source_agent,
                        "targetAgent": del.target_agent
                    }),
                )
                .await
            {
                emit_event(&app, &evt);
            }
        }

        let _ = repo
            .create_execution(
                &execution_id,
                &conversation_id,
                agent_info.id,
                delegation.as_ref().map(|d| d.id.as_str()),
                Some(&built.snapshot.id),
                existing_native.as_deref(),
            )
            .await;

        let cancel_token = process_manager
            .register(
                execution_id.clone(),
                conversation_id.clone(),
                agent_info.id.as_str().to_string(),
            )
            .await;

        let _ = app.emit(
            "conversation://execution-state",
            ExecutionStateChangedEvent {
                conversation_id: conversation_id.clone(),
                execution_id: execution_id.clone(),
                agent_id: agent_info.id,
                status: "running".to_string(),
            },
        );

        if let Ok(start_evt) = repo
            .append_event(
                &conversation_id,
                "agent.turn.started",
                ActorKind::Agent,
                agent_info.id.as_str(),
                Some(&execution_id),
                json!({
                    "agentId": agent_info.id,
                    "executionId": execution_id,
                    "contextSnapshotId": built.snapshot.id,
                    "nativeSessionId": existing_native,
                    "transport": agent_info.transport_label,
                    "delegationId": delegation.as_ref().map(|d| d.id.clone()),
                    "routingMeta": routing_meta,
                }),
            )
            .await
        {
            emit_event(&app, &start_evt);
        }

        let (tx, mut rx) = mpsc::channel::<NormalizedAgentEvent>(128);
        let app_stream = app.clone();
        let conv_stream = conversation_id.clone();
        let exec_stream = execution_id.clone();
        let agent_stream = agent_info.id;
        let repo_stream = repo.clone();
        let pm_stream = process_manager.clone();

        let stream_forwarder = tokio::spawn(async move {
            let mut partial = String::new();
            let mut stderr_lines = Vec::new();
            while let Some(ev) = rx.recv().await {
                match ev {
                    NormalizedAgentEvent::SessionBound { native_session_id } => {
                        let _ = repo_stream
                            .upsert_native_session(&conv_stream, agent_stream, &native_session_id)
                            .await;
                    }
                    NormalizedAgentEvent::TextDelta { text } => {
                        partial.push_str(&text);
                        let _ = app_stream.emit(
                            "conversation://stream-delta",
                            StreamDeltaEvent {
                                conversation_id: conv_stream.clone(),
                                execution_id: exec_stream.clone(),
                                agent_id: agent_stream,
                                delta: text,
                            },
                        );
                    }
                    NormalizedAgentEvent::ToolActivity {
                        tool_name,
                        summary,
                        status,
                    } => {
                        let status_str = match status {
                            ToolStatus::Started => "started",
                            ToolStatus::Completed => "completed",
                            ToolStatus::Failed => "failed",
                        };
                        let _ = app_stream.emit(
                            "conversation://tool-activity",
                            ToolActivityEvent {
                                conversation_id: conv_stream.clone(),
                                execution_id: exec_stream.clone(),
                                agent_id: agent_stream,
                                tool_name,
                                summary,
                                status: status_str.to_string(),
                            },
                        );
                    }
                    NormalizedAgentEvent::ApprovalRequested(req) => {
                        let approval = CommandApprovalRequest {
                            id: format!("cmd_app_{}", Uuid::new_v4().simple()),
                            conversation_id: conv_stream.clone(),
                            execution_id: exec_stream.clone(),
                            agent_id: agent_stream,
                            kind: req.kind,
                            command: req.command,
                            cwd: req.cwd,
                            reason: req.reason,
                            network_host: req.network_host,
                            status: CommandApprovalStatus::Pending,
                            created_at: chrono::Utc::now().to_rfc3339(),
                        };

                        pm_stream
                            .register_command_approval(approval.clone(), req.respond_tx)
                            .await;

                        if let Ok(req_evt) = repo_stream
                            .append_event(
                                &conv_stream,
                                "agent.command_approval.requested",
                                ActorKind::Agent,
                                agent_stream.as_str(),
                                Some(&exec_stream),
                                json!({ "approval": approval }),
                            )
                            .await
                        {
                            emit_event(&app_stream, &req_evt);
                        }

                        notify_command_approval_needed(&app_stream, &approval);
                    }
                    NormalizedAgentEvent::StderrDiagnostic { line } => {
                        if stderr_lines.len() < 12 {
                            stderr_lines.push(line);
                        }
                    }
                }
            }
            (partial, stderr_lines)
        });

        let adapter = get_adapter(agent_info.id);
        let req = AgentTurnRequest {
            executable_path: PathBuf::from(exe_str),
            workspace_root: workspace.as_ref().map(|w| PathBuf::from(&w.root_path)),
            native_session_id: existing_native,
            prompt: built.snapshot.compiled_prompt.clone(),
            permission_scope: scope,
            model_override: agent_info.default_model.clone(),
        };

        let first_attempt = adapter
            .execute_turn(req.clone(), cancel_token.clone(), tx.clone())
            .await;

        let result = match first_attempt {
            Err(AdapterError::ExecutionFailed(ref err_msg))
                if req.native_session_id.is_some()
                    && !cancel_token.is_cancelled()
                    && is_stale_session_error(err_msg) =>
            {
                let _ = tx
                    .send(NormalizedAgentEvent::ToolActivity {
                        tool_name: "session".to_string(),
                        summary: "Previous session not found; starting a fresh session...".to_string(),
                        status: ToolStatus::Completed,
                    })
                    .await;
                let mut fresh_req = req;
                fresh_req.native_session_id = None;
                adapter.execute_turn(fresh_req, cancel_token, tx).await
            }
            other => {
                drop(tx);
                other
            }
        };
        let (partial_text, _stderr_lines) = stream_forwarder.await.unwrap_or_default();

        let cancelled_approvals = process_manager.finish(&execution_id).await;
        for mut cancelled in cancelled_approvals {
            cancelled.status = CommandApprovalStatus::Cancelled;
            if let Ok(evt) = repo
                .append_event(
                    &conversation_id,
                    "agent.command_approval.resolved",
                    ActorKind::System,
                    agent_info.id.as_str(),
                    Some(&execution_id),
                    json!({
                        "approvalId": cancelled.id,
                        "status": cancelled.status,
                    }),
                )
                .await
            {
                emit_event(&app, &evt);
            }
            let _ = app.emit("synapse://command-approval", &cancelled);
        }

        match result {
            Ok(outcome) => {
                if let Some(ref sid) = outcome.native_session_id {
                    let _ = repo
                        .upsert_native_session(&conversation_id, agent_info.id, sid)
                        .await;
                }
                if let Some(ref u) = outcome.usage {
                    let _ = repo
                        .record_agent_usage(
                            &conversation_id,
                            agent_info.id,
                            u.input_tokens,
                            u.output_tokens,
                            u.total_tokens,
                            u.context_window,
                            u.quota_used_percent,
                        )
                        .await;
                }
                let _ = repo
                    .finish_execution(
                        &execution_id,
                        "completed",
                        outcome.native_session_id.as_deref(),
                        None,
                    )
                    .await;

                if let Ok(msg_evt) = repo
                    .append_event(
                        &conversation_id,
                        "agent.message.completed",
                        ActorKind::Agent,
                        agent_info.id.as_str(),
                        Some(&execution_id),
                        json!({
                            "agentId": agent_info.id,
                            "content": outcome.final_text,
                            "nativeSessionId": outcome.native_session_id,
                            "transport": outcome.transport_used,
                            "contextSnapshotId": built.snapshot.id,
                            "delegationId": delegation.as_ref().map(|d| d.id.clone()),
                            "routingMeta": routing_meta,
                        }),
                    )
                    .await
                {
                    emit_event(&app, &msg_evt);
                }

                let has_delegations = !outcome.delegations.is_empty();
                if !has_delegations {
                    let preview: String = outcome
                        .final_text
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("New response is ready.")
                        .chars()
                        .take(120)
                        .collect();
                    notify_if_unfocused(
                        &app,
                        &format!("Synapse · {} responded", agent_info.display_name),
                        &preview,
                    );
                }

                if let Some(ref del) = delegation {
                    let summary_clip: String = outcome.final_text.chars().take(600).collect();
                    let _ = repo
                        .update_delegation_status(
                            &del.id,
                            DelegationStatus::Completed,
                            Some(&summary_clip),
                        )
                        .await;

                    if let Ok(del_done_evt) = repo
                        .append_event(
                            &conversation_id,
                            "agent.delegation.completed",
                            ActorKind::Agent,
                            agent_info.id.as_str(),
                            Some(&execution_id),
                            json!({
                                "delegationId": del.id,
                                "sourceAgent": del.source_agent,
                                "targetAgent": del.target_agent,
                                "resultSummary": outcome.final_text,
                            }),
                        )
                        .await
                    {
                        emit_event(&app, &del_done_evt);
                    }
                }

                // Process any new delegation proposals emitted by this agent
                for prop in outcome.delegations {
                    if prop.target_agent == agent_info.id {
                        continue;
                    }
                    // Pre-build inspectable context snapshot for the proposed delegation
                    let target_has_session = repo
                        .get_native_session(&conversation_id, prop.target_agent)
                        .await
                        .ok()
                        .flatten()
                        .is_some();
                    let del_snap_id = context_builder::build_context_snapshot(
                        &repo,
                        &conversation_id,
                        workspace.as_ref(),
                        prop.target_agent,
                        &prop.task,
                        &prop.files,
                        &connected_peers,
                        None,
                        target_has_session,
                    )
                    .await
                    .ok()
                    .map(|b| {
                        emit_snapshot(&app, &b.snapshot);
                        b.snapshot.id
                    });

                    if let Ok(created_del) = repo
                        .create_delegation(
                            &conversation_id,
                            &execution_id,
                            agent_info.id,
                            prop.target_agent,
                            &prop.task,
                            &prop.reason,
                            del_snap_id.as_deref(),
                            prop.scope,
                        )
                        .await
                    {
                        if let Ok(req_evt) = repo
                            .append_event(
                                &conversation_id,
                                "agent.delegation.requested",
                                ActorKind::Agent,
                                agent_info.id.as_str(),
                                Some(&execution_id),
                                json!({
                                    "delegation": created_del,
                                }),
                            )
                            .await
                        {
                            emit_event(&app, &req_evt);
                            notify_decision_needed(&app, &created_del);
                        }
                    }
                }

                if let Ok(done_evt) = repo
                    .append_event(
                        &conversation_id,
                        "agent.turn.completed",
                        ActorKind::Agent,
                        agent_info.id.as_str(),
                        Some(&execution_id),
                        json!({
                            "executionId": execution_id,
                            "durationMs": started_at.elapsed().as_millis() as u64,
                        }),
                    )
                    .await
                {
                    emit_event(&app, &done_evt);
                }

                let _ = app.emit(
                    "conversation://execution-state",
                    ExecutionStateChangedEvent {
                        conversation_id,
                        execution_id,
                        agent_id: agent_info.id,
                        status: "completed".to_string(),
                    },
                );
            }
            Err(AdapterError::Cancelled) => {
                let _ = repo
                    .finish_execution(&execution_id, "cancelled", None, Some("Cancelled by user"))
                    .await;
                if let Some(ref del) = delegation {
                    let _ = repo
                        .update_delegation_status(&del.id, DelegationStatus::Cancelled, None)
                        .await;
                }
                if let Ok(cancel_evt) = repo
                    .append_event(
                        &conversation_id,
                        "agent.execution.cancelled",
                        ActorKind::System,
                        agent_info.id.as_str(),
                        Some(&execution_id),
                        json!({
                            "agentId": agent_info.id,
                            "executionId": execution_id,
                            "partialContent": partial_text,
                        }),
                    )
                    .await
                {
                    emit_event(&app, &cancel_evt);
                }
                let _ = app.emit(
                    "conversation://execution-state",
                    ExecutionStateChangedEvent {
                        conversation_id,
                        execution_id,
                        agent_id: agent_info.id,
                        status: "cancelled".to_string(),
                    },
                );
            }
            Err(err) => {
                let _ = fail_turn(
                    &app,
                    &repo,
                    &conversation_id,
                    &execution_id,
                    agent_info.id,
                    delegation.as_ref(),
                    &err.to_string(),
                    &partial_text,
                )
                .await;
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
async fn fail_turn(
    app: &AppHandle,
    repo: &Repository,
    conversation_id: &str,
    execution_id: &str,
    agent_id: AgentProvider,
    delegation: Option<&DelegationRequest>,
    error_message: &str,
    partial_text: &str,
) -> Result<(), String> {
    let _ = repo
        .finish_execution(execution_id, "failed", None, Some(error_message))
        .await;
    if let Some(del) = delegation {
        let _ = repo
            .update_delegation_status(&del.id, DelegationStatus::Failed, Some(error_message))
            .await;
    }
    if let Ok(fail_evt) = repo
        .append_event(
            conversation_id,
            "agent.execution.failed",
            ActorKind::System,
            agent_id.as_str(),
            Some(execution_id),
            json!({
                "agentId": agent_id,
                "executionId": execution_id,
                "message": error_message,
                "partialContent": partial_text,
            }),
        )
        .await
    {
        emit_event(app, &fail_evt);
    }
    let _ = app.emit(
        "conversation://execution-state",
        ExecutionStateChangedEvent {
            conversation_id: conversation_id.to_string(),
            execution_id: execution_id.to_string(),
            agent_id,
            status: "failed".to_string(),
        },
    );
    let preview: String = error_message.chars().take(120).collect();
    notify_if_unfocused(
        app,
        &format!("Synapse · Error in {}", agent_id.display_name()),
        &preview,
    );
    Ok(())
}

pub async fn resolve_command_approval(
    app: &AppHandle,
    repo: &Repository,
    process_manager: &ProcessManager,
    approval_id: &str,
    decision: CommandApprovalDecision,
) -> Result<(), String> {
    let resolved = process_manager
        .resolve_command_approval(approval_id, decision)
        .await
        .ok_or_else(|| "Command approval request is no longer active.".to_string())?;

    if let Ok(evt) = repo
        .append_event(
            &resolved.conversation_id,
            "agent.command_approval.resolved",
            ActorKind::User,
            "user",
            Some(&resolved.execution_id),
            json!({
                "approvalId": resolved.id,
                "status": resolved.status,
            }),
        )
        .await
    {
        emit_event(app, &evt);
    }

    let _ = app.emit("synapse://command-approval", &resolved);
    Ok(())
}

fn emit_event(app: &AppHandle, event: &CanonicalEvent) {
    let _ = app.emit("conversation://event", event);
}

fn emit_snapshot(app: &AppHandle, snapshot: &ContextSnapshot) {
    let _ = app.emit("conversation://snapshot", snapshot);
}

fn notify_command_approval_needed(app: &AppHandle, req: &CommandApprovalRequest) {
    let _ = app.emit("synapse://command-approval", req);

    let title = format!(
        "Synapse · Command approval ({})",
        req.agent_id.display_name()
    );
    let summary = req
        .command
        .as_deref()
        .or(req.reason.as_deref())
        .unwrap_or("Requires elevated permission");
    let body = if let Some(ref host) = req.network_host {
        format!("{summary}\nHost: {host}")
    } else {
        summary.to_string()
    };

    let app_bg = app.clone();
    tokio::task::spawn_blocking(move || {
        let _ = notifications::send_desktop_notification(&app_bg, &title, &body);
    });

    if let Some(main_win) = app.get_webview_window("main") {
        if !main_win.is_focused().unwrap_or(false) {
            let _ = main_win.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
}

fn notify_decision_needed(app: &AppHandle, del: &DelegationRequest) {
    let _ = app.emit(
        "synapse://decision-needed",
        DecisionNeededEvent {
            delegation_id: del.id.clone(),
            conversation_id: del.conversation_id.clone(),
            source_agent: del.source_agent,
            target_agent: del.target_agent,
            reason: del.reason.clone(),
            task_description: del.task_description.clone(),
        },
    );

    let title = format!(
        "Synapse · Decision needed ({} -> {})",
        del.source_agent.display_name(),
        del.target_agent.display_name()
    );
    let body = format!("{}\n{}", del.reason, del.task_description);
    let app_bg = app.clone();
    tokio::task::spawn_blocking(move || {
        let _ = notifications::send_desktop_notification(&app_bg, &title, &body);
    });

    if let Some(main_win) = app.get_webview_window("main") {
        if !main_win.is_focused().unwrap_or(false) {
            let _ = main_win.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
}

fn notify_if_unfocused(app: &AppHandle, title: &str, body: &str) {
    let is_focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    if is_focused {
        return;
    }

    let app_bg = app.clone();
    let t = title.to_string();
    let b = body.to_string();
    tokio::task::spawn_blocking(move || {
        let _ = notifications::send_desktop_notification(&app_bg, &t, &b);
    });

    if let Some(main_win) = app.get_webview_window("main") {
        let _ = main_win.request_user_attention(Some(UserAttentionType::Informational));
    }
}

fn is_stale_session_error(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    let missing = lower.contains("not found") || lower.contains("does not exist");
    lower.contains("error resuming session")
        || lower.contains("no previous sessions found")
        || lower.contains("invalid session")
        || (missing
            && (lower.contains("session")
                || lower.contains("conversation")
                || lower.contains("thread")))
}

#[cfg(test)]
mod tests {
    use super::is_stale_session_error;

    #[test]
    fn detects_stale_resume_session_errors() {
        assert!(is_stale_session_error(
            "Error resuming session: No previous sessions found for this project."
        ));
        assert!(is_stale_session_error("Conversation not found: abc-123"));
        assert!(is_stale_session_error(
            "conversation \"155b691e-2ffc-4fbc-b1bc-1b61be783564\" not found"
        ));
        assert!(!is_stale_session_error("quota exceeded"));
    }
}
