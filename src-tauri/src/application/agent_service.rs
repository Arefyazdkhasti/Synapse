use crate::adapters::get_adapter;
use crate::domain::{AgentInfo, AgentProvider, AgentStatus};
use crate::infrastructure::process_manager::ProcessManager;
use crate::infrastructure::repositories::Repository;
use tokio::task::JoinSet;

pub async fn probe_all_agents(
    repo: &Repository,
    process_manager: &ProcessManager,
) -> Result<Vec<AgentInfo>, String> {
    let configs = repo.list_agent_configs().await.map_err(|e| e.to_string())?;
    let running = process_manager.running_agents().await;

    let mut set = JoinSet::new();
    for (idx, provider) in AgentProvider::all().into_iter().enumerate() {
        let cfg = configs.iter().find(|c| c.agent_id == provider.as_str()).cloned();
        let custom_path = cfg.as_ref().and_then(|c| c.custom_executable_path.clone());
        let enabled = cfg.as_ref().map(|c| c.enabled).unwrap_or(true);
        let default_model = cfg.and_then(|c| c.default_model);
        let is_running = running.iter().any(|(_, _, aid)| aid == provider.as_str());

        set.spawn(async move {
            let adapter = get_adapter(provider);
            let probe = adapter.probe(custom_path.as_deref()).await;
            (idx, provider, custom_path, enabled, default_model, is_running, probe)
        });
    }

    let mut collected = Vec::with_capacity(AgentProvider::all().len());
    while let Some(joined) = set.join_next().await {
        if let Ok(item) = joined {
            collected.push(item);
        }
    }
    collected.sort_by_key(|(idx, ..)| *idx);

    let mut results = Vec::with_capacity(collected.len());
    for (_, provider, custom_path, enabled, default_model, is_running, probe) in collected {
        let effective_status = if !enabled {
            AgentStatus::Unavailable
        } else if is_running {
            AgentStatus::Running
        } else {
            probe.status
        };

        let _ = repo
            .update_agent_probe_cache(
                provider.as_str(),
                probe.status.as_str(),
                probe.version.as_deref(),
                probe.authenticated,
                probe.message.as_deref(),
            )
            .await;

        results.push(AgentInfo {
            id: provider,
            display_name: provider.display_name().to_string(),
            transport_label: provider.transport_label().to_string(),
            status: effective_status,
            executable_path: probe.executable_path,
            custom_executable_path: custom_path,
            version: probe.version,
            authenticated: probe.authenticated,
            status_message: probe.message,
            enabled,
            default_model,
        });
    }

    Ok(results)
}

pub async fn update_agent_config_and_probe(
    repo: &Repository,
    process_manager: &ProcessManager,
    agent_id: AgentProvider,
    custom_executable_path: Option<String>,
    default_model: Option<String>,
    enabled: bool,
) -> Result<Vec<AgentInfo>, String> {
    let clean_path = custom_executable_path
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let clean_model = default_model
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    repo.upsert_agent_config(
        agent_id.as_str(),
        clean_path.as_deref(),
        clean_model.as_deref(),
        enabled,
    )
    .await
    .map_err(|e| e.to_string())?;

    probe_all_agents(repo, process_manager).await
}
