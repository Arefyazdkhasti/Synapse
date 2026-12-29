use crate::adapters::model_catalog;
use crate::application::{
    agent_service, editor_service, orchestrator, router_engine, workspace_service,
};
use crate::domain::{
    ActorKind, AgentInfo, AgentModelOption, AgentProvider, BootstrapPayload,
    CommandApprovalDecision, CommandApprovalRequest, ConversationDetail, ConversationSummary,
    DelegationRequest, RouteRecommendation, Workspace,
};
use crate::infrastructure::process_manager::ProcessManager;
use crate::infrastructure::repositories::Repository;
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::RwLock;

pub struct AppState {
    pub repo: Repository,
    pub process_manager: ProcessManager,
    pub model_cache: RwLock<HashMap<AgentProvider, Vec<AgentModelOption>>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveExecutionSummary {
    pub execution_id: String,
    pub conversation_id: String,
    pub agent_id: AgentProvider,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveStatusPayload {
    pub running_executions: Vec<LiveExecutionSummary>,
    pub pending_delegations: Vec<DelegationRequest>,
    pub pending_command_approvals: Vec<CommandApprovalRequest>,
    pub active_agent_count: usize,
}

#[tauri::command]
pub async fn bootstrap_app(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let workspaces = state.repo.list_workspaces().await.map_err(|e| e.to_string())?;
    let agents = agent_service::probe_all_agents(&state.repo, &state.process_manager).await?;
    let conversations = state
        .repo
        .list_conversations(None)
        .await
        .map_err(|e| e.to_string())?;

    Ok(BootstrapPayload {
        workspaces,
        agents,
        conversations,
    })
}

#[tauri::command]
pub async fn create_workspace(
    state: State<'_, AppState>,
    root_path: String,
) -> Result<Workspace, String> {
    workspace_service::create_workspace(&state.repo, &root_path).await
}

#[tauri::command]
pub async fn delete_workspace(state: State<'_, AppState>, workspace_id: String) -> Result<(), String> {
    state
        .repo
        .delete_workspace(&workspace_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_workspace_files(
    state: State<'_, AppState>,
    workspace_id: String,
) -> Result<Vec<String>, String> {
    let ws = state
        .repo
        .get_workspace(&workspace_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Workspace not found".to_string())?;
    workspace_service::list_workspace_files(&ws.root_path, 300)
}

#[tauri::command]
pub async fn probe_agents(state: State<'_, AppState>) -> Result<Vec<AgentInfo>, String> {
    agent_service::probe_all_agents(&state.repo, &state.process_manager).await
}

#[tauri::command]
pub async fn list_agent_models(
    state: State<'_, AppState>,
    agent_id: AgentProvider,
) -> Result<Vec<AgentModelOption>, String> {
    let configs = state.repo.list_agent_configs().await.map_err(|e| e.to_string())?;
    let custom_path = configs
        .into_iter()
        .find(|c| c.agent_id == agent_id.as_str())
        .and_then(|c| c.custom_executable_path);
    let models = model_catalog::list_models_for_provider(agent_id, custom_path.as_deref()).await;
    state.model_cache.write().await.insert(agent_id, models.clone());
    Ok(models)
}

#[tauri::command]
pub async fn list_all_agent_models(
    state: State<'_, AppState>,
) -> Result<HashMap<AgentProvider, Vec<AgentModelOption>>, String> {
    let configs = state.repo.list_agent_configs().await.map_err(|e| e.to_string())?;
    let mut set = tokio::task::JoinSet::new();
    for provider in AgentProvider::all() {
        let custom_path = configs
            .iter()
            .find(|c| c.agent_id == provider.as_str())
            .and_then(|c| c.custom_executable_path.clone());
        set.spawn(async move {
            let models =
                model_catalog::list_models_for_provider(provider, custom_path.as_deref()).await;
            (provider, models)
        });
    }
    let mut map = HashMap::new();
    while let Some(res) = set.join_next().await {
        if let Ok((provider, models)) = res {
            map.insert(provider, models);
        }
    }
    *state.model_cache.write().await = map.clone();
    Ok(map)
}

#[tauri::command]
pub async fn update_agent_config(
    state: State<'_, AppState>,
    agent_id: AgentProvider,
    custom_executable_path: Option<String>,
    default_model: Option<String>,
    enabled: bool,
) -> Result<Vec<AgentInfo>, String> {
    agent_service::update_agent_config_and_probe(
        &state.repo,
        &state.process_manager,
        agent_id,
        custom_executable_path,
        default_model,
        enabled,
    )
    .await
}

#[tauri::command]
pub async fn list_conversations(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
) -> Result<Vec<ConversationSummary>, String> {
    state
        .repo
        .list_conversations(workspace_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn create_conversation(
    state: State<'_, AppState>,
    workspace_id: Option<String>,
    title: Option<String>,
) -> Result<ConversationSummary, String> {
    let final_title = title
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "New Conversation".to_string());

    let conv = state
        .repo
        .create_conversation(workspace_id.as_deref(), &final_title)
        .await
        .map_err(|e| e.to_string())?;

    let _ = state
        .repo
        .append_event(
            &conv.id,
            "conversation.created",
            ActorKind::System,
            "system",
            None,
            json!({ "title": conv.title, "workspaceId": conv.workspace_id }),
        )
        .await;

    Ok(conv)
}

#[tauri::command]
pub async fn rename_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
    title: String,
) -> Result<(), String> {
    let clean = title.trim();
    if clean.is_empty() {
        return Err("Conversation title cannot be empty.".to_string());
    }
    state
        .repo
        .rename_conversation(&conversation_id, clean)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn delete_conversation(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<(), String> {
    state
        .process_manager
        .cancel_conversation(&conversation_id)
        .await;
    state
        .repo
        .delete_conversation(&conversation_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_conversation_detail(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<ConversationDetail, String> {
    state
        .repo
        .get_conversation_detail(&conversation_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Conversation not found.".to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn send_message(
    app: AppHandle,
    state: State<'_, AppState>,
    conversation_id: String,
    content: String,
    selected_agent: Option<AgentProvider>,
    selected_files: Vec<String>,
    execution_scope: Option<crate::domain::ExecutionScope>,
    auto_route: Option<bool>,
    model_override: Option<String>,
    use_ai_router: Option<bool>,
) -> Result<(), String> {
    let model_cache = state.model_cache.read().await.clone();
    orchestrator::send_user_message(
        app,
        state.repo.clone(),
        state.process_manager.clone(),
        conversation_id,
        content,
        selected_agent,
        selected_files,
        execution_scope,
        orchestrator::SendMessageOptions {
            auto_route: auto_route.unwrap_or(false),
            model_override,
            use_ai_router: use_ai_router.unwrap_or(true),
            model_cache,
        },
    )
    .await
}

#[tauri::command]
pub async fn recommend_route(
    state: State<'_, AppState>,
    prompt: String,
    current_agent: Option<AgentProvider>,
    selected_files: Vec<String>,
    execution_scope: Option<crate::domain::ExecutionScope>,
    allow_ai_fallback: Option<bool>,
) -> Result<RouteRecommendation, String> {
    let agents = agent_service::probe_all_agents(&state.repo, &state.process_manager).await?;
    let model_cache = state.model_cache.read().await.clone();
    router_engine::recommend_route(
        &prompt,
        &agents,
        &model_cache,
        current_agent,
        &selected_files,
        execution_scope.unwrap_or(crate::domain::ExecutionScope::WorkspaceWrite),
        allow_ai_fallback.unwrap_or(false),
    )
    .await
}

#[tauri::command]
pub async fn cancel_conversation_executions(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<usize, String> {
    Ok(state
        .process_manager
        .cancel_conversation(&conversation_id)
        .await)
}

#[tauri::command]
pub async fn approve_delegation(
    app: AppHandle,
    state: State<'_, AppState>,
    delegation_id: String,
) -> Result<(), String> {
    orchestrator::approve_delegation(
        app,
        state.repo.clone(),
        state.process_manager.clone(),
        delegation_id,
    )
    .await
}

#[tauri::command]
pub async fn reject_delegation(
    app: AppHandle,
    state: State<'_, AppState>,
    delegation_id: String,
) -> Result<(), String> {
    orchestrator::reject_delegation(app, state.repo.clone(), delegation_id).await
}

#[tauri::command]
pub async fn resolve_command_approval(
    app: AppHandle,
    state: State<'_, AppState>,
    approval_id: String,
    decision: CommandApprovalDecision,
) -> Result<(), String> {
    orchestrator::resolve_command_approval(
        &app,
        &state.repo,
        &state.process_manager,
        &approval_id,
        decision,
    )
    .await
}

#[tauri::command]
pub async fn get_live_status(state: State<'_, AppState>) -> Result<LiveStatusPayload, String> {
    let running_raw = state.process_manager.running_agents().await;
    let running_executions = running_raw
        .into_iter()
        .filter_map(|(execution_id, conversation_id, aid)| {
            AgentProvider::from_str(&aid).map(|agent_id| LiveExecutionSummary {
                execution_id,
                conversation_id,
                agent_id,
            })
        })
        .collect();

    let pending_delegations = state
        .repo
        .list_all_pending_delegations()
        .await
        .map_err(|e| e.to_string())?;
    let pending_command_approvals = state.process_manager.list_pending_approvals().await;

    let agents = agent_service::probe_all_agents(&state.repo, &state.process_manager).await?;
    let active_agent_count = agents
        .iter()
        .filter(|a| {
            a.enabled
                && matches!(
                    a.status,
                    crate::domain::AgentStatus::Available | crate::domain::AgentStatus::Running
                )
        })
        .count();

    Ok(LiveStatusPayload {
        running_executions,
        pending_delegations,
        pending_command_approvals,
        active_agent_count,
    })
}

pub fn configure_mini_macos_window(win: &tauri::WebviewWindow, bring_to_front: bool) {
    #[cfg(target_os = "macos")]
    {
        let win_handle = win.clone();
        let _ = win.run_on_main_thread(move || {
            if let Ok(ns_ptr) = win_handle.ns_window() {
                unsafe {
                    let ns_window = ns_ptr as *mut objc2::runtime::AnyObject;
                    if !ns_window.is_null() {
                        // NSWindowCollectionBehaviorCanJoinAllSpaces (1 << 0)
                        // | NSWindowCollectionBehaviorIgnoresCycle (1 << 6)
                        // | NSWindowCollectionBehaviorFullScreenAuxiliary (1 << 8)
                        let behavior: usize = (1 << 0) | (1 << 6) | (1 << 8);
                        let _: () = objc2::msg_send![ns_window, setCollectionBehavior: behavior];
                        // NSStatusWindowLevel (25) allows floating over fullscreen Spaces/apps
                        let level: isize = 25;
                        let _: () = objc2::msg_send![ns_window, setLevel: level];
                        let _: () = objc2::msg_send![ns_window, setHidesOnDeactivate: false];
                        if bring_to_front {
                            let _: () = objc2::msg_send![ns_window, orderFrontRegardless];
                        }
                    }
                }
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (win, bring_to_front);
}

#[tauri::command]
pub async fn toggle_mini_window(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("mini")
        .ok_or_else(|| "Mini window not found".to_string())?;
    let is_visible = win.is_visible().unwrap_or(false);
    if is_visible {
        win.hide().map_err(|e| e.to_string())?;
        let _ = app.emit("synapse://mini-visibility", false);
        Ok(false)
    } else {
        win.show().map_err(|e| e.to_string())?;
        configure_mini_macos_window(&win, true);
        let _ = app.emit("synapse://mini-visibility", true);
        Ok(true)
    }
}

#[tauri::command]
pub async fn hide_mini_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("mini") {
        win.hide().map_err(|e| e.to_string())?;
        let _ = app.emit("synapse://mini-visibility", false);
    }
    Ok(())
}

#[tauri::command]
pub async fn focus_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        win.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn send_test_notification(app: AppHandle) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        crate::infrastructure::notifications::send_desktop_notification(
            &app,
            "Synapse · Test Notification",
            "Synapse desktop notifications are connected and working.",
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_in_editor(
    path: String,
    line: Option<u32>,
    column: Option<u32>,
    workspace_root: Option<String>,
    preferred_editor: Option<String>,
) -> Result<String, String> {
    editor_service::open_file_in_editor(
        &path,
        line,
        column,
        workspace_root.as_deref(),
        preferred_editor.as_deref(),
    )
}
