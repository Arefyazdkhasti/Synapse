use crate::domain::{
    ActorKind, AgentProvider, CanonicalEvent, ContextSnapshot, DelegationRequest, DelegationStatus,
    Workspace,
};
use crate::infrastructure::repositories::Repository;
use std::path::{Path, PathBuf};

const MAX_RECENT_EVENTS: usize = 10;
const MAX_FILE_BYTES: usize = 24 * 1024;

pub struct BuiltContext {
    pub snapshot: ContextSnapshot,
}

/// Builds an inspectable, bounded ContextSnapshot tailored for `target_agent`,
/// avoiding blindly dumping unbounded conversation logs.
pub async fn build_context_snapshot(
    repo: &Repository,
    conversation_id: &str,
    workspace: Option<&Workspace>,
    target_agent: AgentProvider,
    user_or_delegated_prompt: &str,
    selected_files: &[String],
    connected_peers: &[AgentProvider],
    delegation_context: Option<&DelegationRequest>,
    has_native_session: bool,
) -> Result<BuiltContext, String> {
    let events = repo
        .list_events(conversation_id)
        .await
        .map_err(|e| e.to_string())?;
    let delegations = repo
        .list_delegations(conversation_id)
        .await
        .map_err(|e| e.to_string())?;

    let mut summary_items = Vec::new();
    summary_items.push("System Instructions".to_string());

    let mut prompt = String::new();
    prompt.push_str("You are participating as ");
    prompt.push_str(target_agent.display_name());
    prompt.push_str(" inside Synapse, a shared multi-agent developer workspace.\n");

    if let Some(ws) = workspace {
        prompt.push_str(&format!(
            "Active Workspace: {} ({})\n",
            ws.name, ws.root_path
        ));
    }

    // Peer delegation instructions (only listing available peers other than self)
    let peers: Vec<&'static str> = connected_peers
        .iter()
        .filter(|p| **p != target_agent)
        .map(|p| p.as_str())
        .collect();
    if !peers.is_empty() {
        prompt.push_str(&format!(
            "\nCollaboration Protocol:\nConnected peer agents available via user-approved delegation: [{}].\n\
             If you genuinely need an independent review, second opinion, or specialized analysis from a peer agent, \
             emit an XML block at the end of your response in this exact format:\n\
             <synapse_delegate to=\"<peer_id>\" scope=\"read-only\">\n\
               <reason>Concise reason for delegation</reason>\n\
               <task>Specific task for the peer agent</task>\n\
               <files>comma-separated relative file paths if applicable</files>\n\
             </synapse_delegate>\n\
             Do NOT emit <synapse_delegate> unless another agent's input is truly needed.\n",
            peers.join(", ")
        ));
    }

    // Gather message history (skip the just-appended user message to avoid duplicating Current Request;
    // when resuming an independent native session, only forward turns since this agent's last turn).
    let mut relevant: Vec<&CanonicalEvent> = events
        .iter()
        .filter(|e| {
            matches!(
                e.event_type.as_str(),
                "message.created" | "agent.message.completed"
            )
        })
        .collect();

    if let Some(last) = relevant.last() {
        if last.event_type == "message.created"
            && last
                .payload
                .get("promptBody")
                .and_then(|v| v.as_str())
                .map(|s| s.trim() == user_or_delegated_prompt.trim())
                .unwrap_or(false)
        {
            relevant.pop();
        }
    }

    if has_native_session {
        if let Some(last_self_idx) = relevant
            .iter()
            .rposition(|e| e.actor_kind == ActorKind::Agent && e.actor_id == target_agent.as_str())
        {
            relevant = relevant.split_off(last_self_idx + 1);
        }
    }

    if !relevant.is_empty() {
        let older_count = relevant.len().saturating_sub(MAX_RECENT_EVENTS);
        let recent_slice = &relevant[older_count..];
        summary_items.push(format!("Shared History ({} turns)", relevant.len()));

        prompt.push_str("\n--- Shared Conversation Context ---\n");
        if older_count > 0 {
            prompt.push_str(&format!(
                "[Earlier history: {} prior turns omitted for brevity; focus on recent turns below]\n",
                older_count
            ));
        }

        for ev in recent_slice {
            let speaker = match ev.actor_kind {
                ActorKind::User => "User".to_string(),
                ActorKind::Agent => AgentProvider::from_str(&ev.actor_id)
                    .map(|p| p.display_name().to_string())
                    .unwrap_or_else(|| ev.actor_id.clone()),
                ActorKind::System => "System".to_string(),
            };
            let content = ev
                .payload
                .get("content")
                .or_else(|| ev.payload.get("resultSummary"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !content.is_empty() {
                let clipped = truncate_chars(content, 2400);
                prompt.push_str(&format!("[{speaker}]: {clipped}\n\n"));
            }
        }
    }

    // Include completed delegation results explicitly if relevant
    let completed_dels: Vec<&DelegationRequest> = delegations
        .iter()
        .filter(|d| d.status == DelegationStatus::Completed)
        .collect();
    if !completed_dels.is_empty() {
        summary_items.push(format!(
            "Delegation Results ({})",
            completed_dels.len()
        ));
    }

    if let Some(del) = delegation_context {
        summary_items.push(format!(
            "Delegation from {}",
            del.source_agent.display_name()
        ));
        prompt.push_str(&format!(
            "\n--- Approved Delegation Task ---\nRequested by: {}\nReason: {}\nScope: {}\nTask: {}\n",
            del.source_agent.display_name(),
            del.reason,
            del.permission_scope.as_str(),
            del.task_description
        ));
    }

    // Workspace-scoped selected files
    let mut attached_files = Vec::new();
    if let Some(ws) = workspace {
        let ws_root = Path::new(&ws.root_path);
        for rel in selected_files {
            if let Some((clean_rel, file_contents)) = read_scoped_file(ws_root, rel) {
                summary_items.push(clean_rel.clone());
                attached_files.push(clean_rel.clone());
                prompt.push_str(&format!(
                    "\n--- Selected File: {} ---\n```\n{}\n```\n",
                    clean_rel, file_contents
                ));
            }
        }
    }

    prompt.push_str("\n--- Current Request ---\n");
    prompt.push_str(user_or_delegated_prompt);
    prompt.push('\n');

    let snapshot = repo
        .create_context_snapshot(
            conversation_id,
            target_agent,
            &summary_items,
            &prompt,
            &attached_files,
        )
        .await
        .map_err(|e| e.to_string())?;

    Ok(BuiltContext { snapshot })
}

fn read_scoped_file(ws_root: &Path, rel_path: &str) -> Option<(String, String)> {
    let trimmed = rel_path.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let root_canon = ws_root.canonicalize().ok()?;
    let candidate = PathBuf::from(ws_root).join(trimmed);
    let canon = candidate.canonicalize().ok()?;
    if !canon.starts_with(&root_canon) || !canon.is_file() {
        return None;
    }
    let bytes = std::fs::read(&canon).ok()?;
    let mut text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_FILE_BYTES)]).to_string();
    if bytes.len() > MAX_FILE_BYTES {
        text.push_str("\n... [truncated]");
    }
    Some((trimmed.to_string(), text))
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str(" ...[truncated]");
    out
}
