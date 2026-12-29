pub mod claude;
pub mod codex;
pub mod cursor;
pub mod delegation_parser;
pub mod gemini;
pub mod grok;
pub mod model_catalog;
pub mod opencode;

use crate::domain::{AgentProvider, AgentStatus, CommandApprovalDecision, ExecutionScope};
use async_trait::async_trait;
use delegation_parser::ParsedDelegation;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use thiserror::Error;
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("Authentication required: {0}")]
    AuthRequired(String),
    #[error("Execution cancelled")]
    Cancelled,
    #[error("Process execution failed: {0}")]
    ExecutionFailed(String),
}

#[derive(Debug, Clone)]
pub struct AgentProbeResult {
    pub status: AgentStatus,
    pub executable_path: Option<String>,
    pub version: Option<String>,
    pub authenticated: Option<bool>,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AgentTurnRequest {
    pub executable_path: PathBuf,
    pub workspace_root: Option<PathBuf>,
    pub native_session_id: Option<String>,
    pub prompt: String,
    pub permission_scope: ExecutionScope,
    pub model_override: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolStatus {
    Started,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Default)]
pub struct TurnUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub total_tokens: i64,
    pub context_window: Option<i64>,
    pub quota_used_percent: Option<f64>,
}

#[derive(Debug)]
pub struct AdapterApprovalRequest {
    pub kind: String,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub reason: Option<String>,
    pub network_host: Option<String>,
    pub respond_tx: oneshot::Sender<CommandApprovalDecision>,
}

#[derive(Debug)]
pub enum NormalizedAgentEvent {
    SessionBound {
        native_session_id: String,
    },
    TextDelta {
        text: String,
    },
    ToolActivity {
        tool_name: String,
        summary: String,
        status: ToolStatus,
    },
    ApprovalRequested(AdapterApprovalRequest),
    StderrDiagnostic {
        line: String,
    },
}

#[derive(Debug, Clone)]
pub struct AgentTurnOutcome {
    pub final_text: String,
    pub native_session_id: Option<String>,
    pub transport_used: String,
    pub delegations: Vec<ParsedDelegation>,
    pub usage: Option<TurnUsage>,
}

#[async_trait]
pub trait AgentAdapter: Send + Sync {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult;
    async fn execute_turn(
        &self,
        req: AgentTurnRequest,
        cancel_token: CancellationToken,
        tx: mpsc::Sender<NormalizedAgentEvent>,
    ) -> Result<AgentTurnOutcome, AdapterError>;
}

pub fn get_adapter(provider: AgentProvider) -> Box<dyn AgentAdapter> {
    match provider {
        AgentProvider::Gemini => Box::new(gemini::GeminiAdapter),
        AgentProvider::Codex => Box::new(codex::CodexAdapter),
        AgentProvider::Claude => Box::new(claude::ClaudeAdapter),
        AgentProvider::Opencode => Box::new(opencode::OpenCodeAdapter),
        AgentProvider::Grok => Box::new(grok::GrokAdapter),
        AgentProvider::Cursor => Box::new(cursor::CursorAdapter),
    }
}

/// Resolves an executable path from a custom override, current PATH, or standard macOS CLI directories.
pub fn resolve_executable(binary_name: &str, custom_path: Option<&str>) -> Result<PathBuf, AgentProbeResult> {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Ok(p);
        }
        return Err(AgentProbeResult {
            status: AgentStatus::ConfigurationError,
            executable_path: Some(custom.to_string()),
            version: None,
            authenticated: None,
            message: Some(format!("Configured executable path not found: {custom}")),
        });
    }

    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(path_env) = std::env::var("PATH") {
        search_dirs.extend(std::env::split_paths(&path_env));
    }

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        search_dirs.push(home.join(".local/bin"));
        search_dirs.push(home.join(".grok/bin"));
        search_dirs.push(home.join(".opencode/bin"));
        search_dirs.push(home.join(".bun/bin"));
        search_dirs.push(home.join(".npm-global/bin"));
        search_dirs.push(home.join(".cargo/bin"));
        search_dirs.push(home.join(".nvm/current/bin"));
    }
    search_dirs.push(PathBuf::from("/opt/homebrew/bin"));
    search_dirs.push(PathBuf::from("/usr/local/bin"));

    for dir in search_dirs {
        let candidate = dir.join(binary_name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }

    Err(AgentProbeResult {
        status: AgentStatus::NotInstalled,
        executable_path: None,
        version: None,
        authenticated: None,
        message: Some(format!("Executable `{binary_name}` was not found on your system.")),
    })
}

static LOGIN_ENV: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Captures environment variables from the user's macOS login shell once so GUI `.app`
/// launches inherit `GEMINI_API_KEY`, proxy variables, and custom `PATH` from `~/.zshrc`.
pub fn login_shell_env() -> &'static HashMap<String, String> {
    LOGIN_ENV.get_or_init(|| {
        let mut map = HashMap::new();
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".to_string());
        if let Ok(output) = std::process::Command::new(shell)
            .args(["-lic", "printf '__SYNAPSE_ENV_START__\\n'; env"])
            .stdin(std::process::Stdio::null())
            .output()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some((_, tail)) = stdout.split_once("__SYNAPSE_ENV_START__\n") {
                for line in tail.lines() {
                    if let Some((k, v)) = line.split_once('=') {
                        if !k.is_empty() && !k.contains(char::is_whitespace) {
                            map.insert(k.to_string(), v.to_string());
                        }
                    }
                }
            }
        }
        map
    })
}

pub fn get_env_var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| login_shell_env().get(name).cloned().filter(|v| !v.trim().is_empty()))
}

const FORWARDED_ENV_KEYS: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "XAI_API_KEY",
    "GROK_API_KEY",
    "CURSOR_API_KEY",
    "OPENROUTER_API_KEY",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
];

fn apply_inherited_env(cmd: &mut Command) {
    cmd.env("PATH", augmented_path_env());
    let shell_env = login_shell_env();
    for key in FORWARDED_ENV_KEYS {
        if std::env::var_os(key).is_none() {
            if let Some(val) = shell_env.get(*key) {
                if !val.trim().is_empty() {
                    cmd.env(key, val);
                }
            }
        }
    }
}

/// Builds a richer PATH string for spawned CLI subprocesses when launched from a macOS GUI app bundle.
pub fn augmented_path_env() -> String {
    let mut parts: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        parts.push(home.join(".local/bin"));
        parts.push(home.join(".grok/bin"));
        parts.push(home.join(".opencode/bin"));
        parts.push(home.join(".bun/bin"));
        parts.push(home.join(".npm-global/bin"));
        parts.push(home.join(".cargo/bin"));
    }
    parts.push(PathBuf::from("/opt/homebrew/bin"));
    parts.push(PathBuf::from("/usr/local/bin"));
    if let Ok(existing) = std::env::var("PATH") {
        parts.extend(std::env::split_paths(&existing));
    }
    if let Some(shell_path) = login_shell_env().get("PATH") {
        parts.extend(std::env::split_paths(shell_path));
    }
    std::env::join_paths(parts)
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// Configures a `tokio::process::Command` to run in its own process group so cancellation kills child trees cleanly.
pub fn configure_process_group(cmd: &mut Command) {
    apply_inherited_env(cmd);
    #[cfg(unix)]
    unsafe {
        cmd.pre_exec(|| {
            libc::setpgid(0, 0);
            Ok(())
        });
    }
}

/// Sends SIGTERM (and SIGKILL fallback) to the child's process group.
pub async fn kill_child_process_group(child: &mut tokio::process::Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        unsafe {
            libc::killpg(pid as libc::pid_t, libc::SIGTERM);
        }
        tokio::select! {
            _ = child.wait() => return,
            _ = tokio::time::sleep(std::time::Duration::from_millis(600)) => {
                unsafe {
                    libc::killpg(pid as libc::pid_t, libc::SIGKILL);
                }
            }
        }
    }
    let _ = child.kill().await;
    let _ = child.wait().await;
}

pub async fn run_quick_command(exe: &Path, args: &[&str]) -> Result<(bool, String, String), String> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    apply_inherited_env(&mut cmd);
    let output = tokio::time::timeout(std::time::Duration::from_secs(6), cmd.output())
        .await
        .map_err(|_| "Timeout while probing CLI".to_string())?
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Ok((output.status.success(), stdout, stderr))
}
