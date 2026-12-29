use crate::domain::{
    CommandApprovalDecision, CommandApprovalRequest, CommandApprovalStatus,
};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{oneshot, Mutex};
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
struct ActiveRun {
    conversation_id: String,
    agent_id: String,
    cancel_token: CancellationToken,
}

struct PendingApprovalEntry {
    info: CommandApprovalRequest,
    responder: oneshot::Sender<CommandApprovalDecision>,
}

#[derive(Clone, Default)]
pub struct ProcessManager {
    runs: Arc<Mutex<HashMap<String, ActiveRun>>>,
    approvals: Arc<Mutex<HashMap<String, PendingApprovalEntry>>>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(
        &self,
        execution_id: String,
        conversation_id: String,
        agent_id: String,
    ) -> CancellationToken {
        let token = CancellationToken::new();
        let mut guard = self.runs.lock().await;
        guard.insert(
            execution_id,
            ActiveRun {
                conversation_id,
                agent_id,
                cancel_token: token.clone(),
            },
        );
        token
    }

    pub async fn finish(&self, execution_id: &str) -> Vec<CommandApprovalRequest> {
        {
            let mut guard = self.runs.lock().await;
            guard.remove(execution_id);
        }
        let mut app_guard = self.approvals.lock().await;
        let ids: Vec<String> = app_guard
            .iter()
            .filter(|(_, entry)| entry.info.execution_id == execution_id)
            .map(|(k, _)| k.clone())
            .collect();
        let mut cancelled = Vec::new();
        for id in ids {
            if let Some(mut entry) = app_guard.remove(&id) {
                entry.info.status = CommandApprovalStatus::Cancelled;
                let _ = entry.responder.send(CommandApprovalDecision::Decline);
                cancelled.push(entry.info);
            }
        }
        cancelled
    }

    pub async fn cancel_conversation(&self, conversation_id: &str) -> usize {
        let count = {
            let guard = self.runs.lock().await;
            let mut count = 0;
            for run in guard.values() {
                if run.conversation_id == conversation_id {
                    run.cancel_token.cancel();
                    count += 1;
                }
            }
            count
        };

        let mut app_guard = self.approvals.lock().await;
        let ids: Vec<String> = app_guard
            .iter()
            .filter(|(_, entry)| entry.info.conversation_id == conversation_id)
            .map(|(k, _)| k.clone())
            .collect();
        for id in ids {
            if let Some(entry) = app_guard.remove(&id) {
                let _ = entry.responder.send(CommandApprovalDecision::Decline);
            }
        }
        count
    }

    pub async fn running_agents(&self) -> Vec<(String, String, String)> {
        let guard = self.runs.lock().await;
        guard
            .iter()
            .map(|(exec_id, r)| (exec_id.clone(), r.conversation_id.clone(), r.agent_id.clone()))
            .collect()
    }

    pub async fn register_command_approval(
        &self,
        info: CommandApprovalRequest,
        responder: oneshot::Sender<CommandApprovalDecision>,
    ) {
        let mut guard = self.approvals.lock().await;
        guard.insert(info.id.clone(), PendingApprovalEntry { info, responder });
    }

    pub async fn resolve_command_approval(
        &self,
        approval_id: &str,
        decision: CommandApprovalDecision,
    ) -> Option<CommandApprovalRequest> {
        let mut guard = self.approvals.lock().await;
        let mut entry = guard.remove(approval_id)?;
        entry.info.status = match decision {
            CommandApprovalDecision::Accept => CommandApprovalStatus::Approved,
            CommandApprovalDecision::AcceptForSession => CommandApprovalStatus::ApprovedForSession,
            CommandApprovalDecision::Decline => CommandApprovalStatus::Rejected,
        };
        let _ = entry.responder.send(decision);
        Some(entry.info)
    }

    pub async fn list_pending_approvals(&self) -> Vec<CommandApprovalRequest> {
        let guard = self.approvals.lock().await;
        let mut list: Vec<CommandApprovalRequest> =
            guard.values().map(|e| e.info.clone()).collect();
        list.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        list
    }
}
