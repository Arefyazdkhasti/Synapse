use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
struct ActiveRun {
    conversation_id: String,
    agent_id: String,
    cancel_token: CancellationToken,
}

#[derive(Clone, Default)]
pub struct ProcessManager {
    runs: Arc<Mutex<HashMap<String, ActiveRun>>>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(&self, execution_id: String, conversation_id: String, agent_id: String) -> CancellationToken {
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

    pub async fn finish(&self, execution_id: &str) {
        let mut guard = self.runs.lock().await;
        guard.remove(execution_id);
    }

    pub async fn cancel_conversation(&self, conversation_id: &str) -> usize {
        let guard = self.runs.lock().await;
        let mut count = 0;
        for run in guard.values() {
            if run.conversation_id == conversation_id {
                run.cancel_token.cancel();
                count += 1;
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
}
