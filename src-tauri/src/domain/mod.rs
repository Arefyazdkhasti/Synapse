use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentProvider {
    Gemini,
    Codex,
    Claude,
    Opencode,
    Grok,
    Cursor,
}

impl AgentProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentProvider::Gemini => "gemini",
            AgentProvider::Codex => "codex",
            AgentProvider::Claude => "claude",
            AgentProvider::Opencode => "opencode",
            AgentProvider::Grok => "grok",
            AgentProvider::Cursor => "cursor",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "gemini" => Some(AgentProvider::Gemini),
            "codex" => Some(AgentProvider::Codex),
            "claude" => Some(AgentProvider::Claude),
            "opencode" | "open_code" | "open-code" => Some(AgentProvider::Opencode),
            "grok" | "grok-build" | "grok_build" => Some(AgentProvider::Grok),
            "cursor" | "cursor-agent" => Some(AgentProvider::Cursor),
            _ => None,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            AgentProvider::Gemini => "Gemini",
            AgentProvider::Codex => "Codex",
            AgentProvider::Claude => "Claude",
            AgentProvider::Opencode => "OpenCode",
            AgentProvider::Grok => "Grok Build",
            AgentProvider::Cursor => "Cursor",
        }
    }

    pub fn transport_label(&self) -> &'static str {
        match self {
            AgentProvider::Gemini => "Headless JSONL",
            AgentProvider::Codex => "App Server",
            AgentProvider::Claude => "CLI Stream JSON",
            AgentProvider::Opencode => "Run JSON Events",
            AgentProvider::Grok => "Streaming JSON",
            AgentProvider::Cursor => "Agent Stream JSON",
        }
    }

    pub fn all() -> [AgentProvider; 6] {
        [
            AgentProvider::Gemini,
            AgentProvider::Codex,
            AgentProvider::Claude,
            AgentProvider::Opencode,
            AgentProvider::Grok,
            AgentProvider::Cursor,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Available,
    NotInstalled,
    AuthenticationRequired,
    ConfigurationError,
    Running,
    Unavailable,
}

impl AgentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            AgentStatus::Available => "available",
            AgentStatus::NotInstalled => "not_installed",
            AgentStatus::AuthenticationRequired => "authentication_required",
            AgentStatus::ConfigurationError => "configuration_error",
            AgentStatus::Running => "running",
            AgentStatus::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: AgentProvider,
    pub display_name: String,
    pub transport_label: String,
    pub status: AgentStatus,
    pub executable_path: Option<String>,
    pub custom_executable_path: Option<String>,
    pub version: Option<String>,
    pub authenticated: Option<bool>,
    pub status_message: Option<String>,
    pub enabled: bool,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub project_tag: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    pub id: String,
    pub workspace_id: Option<String>,
    pub title: String,
    pub approval_policy: String,
    pub active_agent_count: i64,
    pub has_pending_approval: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    User,
    Agent,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanonicalEvent {
    pub id: String,
    pub conversation_id: String,
    pub seq: i64,
    pub event_type: String,
    pub actor_kind: ActorKind,
    pub actor_id: String,
    pub execution_id: Option<String>,
    pub payload: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExecutionScope {
    ReadOnly,
    WorkspaceWrite,
}

impl ExecutionScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExecutionScope::ReadOnly => "read-only",
            ExecutionScope::WorkspaceWrite => "workspace-write",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "workspace-write" => ExecutionScope::WorkspaceWrite,
            _ => ExecutionScope::ReadOnly,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DelegationStatus {
    Pending,
    Approved,
    Rejected,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl DelegationStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            DelegationStatus::Pending => "pending",
            DelegationStatus::Approved => "approved",
            DelegationStatus::Rejected => "rejected",
            DelegationStatus::Running => "running",
            DelegationStatus::Completed => "completed",
            DelegationStatus::Failed => "failed",
            DelegationStatus::Cancelled => "cancelled",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "approved" => DelegationStatus::Approved,
            "rejected" => DelegationStatus::Rejected,
            "running" => DelegationStatus::Running,
            "completed" => DelegationStatus::Completed,
            "failed" => DelegationStatus::Failed,
            "cancelled" => DelegationStatus::Cancelled,
            _ => DelegationStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DelegationRequest {
    pub id: String,
    pub conversation_id: String,
    pub source_execution_id: String,
    pub source_agent: AgentProvider,
    pub target_agent: AgentProvider,
    pub task_description: String,
    pub reason: String,
    pub context_snapshot_id: Option<String>,
    pub permission_scope: ExecutionScope,
    pub status: DelegationStatus,
    pub result_summary: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextSnapshot {
    pub id: String,
    pub conversation_id: String,
    pub target_agent: AgentProvider,
    pub byte_size: i64,
    pub summary_items: Vec<String>,
    pub compiled_prompt: String,
    pub selected_files: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSession {
    pub id: String,
    pub conversation_id: String,
    pub agent_id: AgentProvider,
    pub native_session_id: String,
    pub last_used_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentExecution {
    pub id: String,
    pub conversation_id: String,
    pub agent_id: AgentProvider,
    pub delegation_id: Option<String>,
    pub context_snapshot_id: Option<String>,
    pub native_session_id: Option<String>,
    pub status: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageStat {
    pub conversation_id: String,
    pub agent_id: AgentProvider,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
    pub last_turn_tokens: i64,
    pub context_window: Option<i64>,
    pub quota_used_percent: Option<f64>,
    pub turns_count: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationDetail {
    pub conversation: ConversationSummary,
    pub events: Vec<CanonicalEvent>,
    pub delegations: Vec<DelegationRequest>,
    pub snapshots: Vec<ContextSnapshot>,
    pub native_sessions: Vec<NativeSession>,
    pub active_executions: Vec<AgentExecution>,
    pub usage_stats: Vec<AgentUsageStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub workspaces: Vec<Workspace>,
    pub agents: Vec<AgentInfo>,
    pub conversations: Vec<ConversationSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentModelOption {
    pub id: String,
    pub display_name: String,
    pub best_for: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteRecommendation {
    pub agent_id: AgentProvider,
    pub agent_name: String,
    pub model_id: String,
    pub model_display_name: String,
    pub reason: String,
    pub cost_comparison: String,
    pub cost_tier: String,
    pub source: String,
    pub confidence: f32,
    pub is_better_than_current: bool,
    pub current_agent_id: Option<AgentProvider>,
    pub current_model_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandApprovalDecision {
    Accept,
    AcceptForSession,
    Decline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandApprovalStatus {
    Pending,
    Approved,
    ApprovedForSession,
    Rejected,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandApprovalRequest {
    pub id: String,
    pub conversation_id: String,
    pub execution_id: String,
    pub agent_id: AgentProvider,
    pub kind: String,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub reason: Option<String>,
    pub network_host: Option<String>,
    pub status: CommandApprovalStatus,
    pub created_at: String,
}
