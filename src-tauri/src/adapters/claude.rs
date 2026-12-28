use super::delegation_parser::extract_delegations;
use super::{
    configure_process_group, kill_child_process_group, resolve_executable, run_quick_command,
    AdapterError, AgentAdapter, AgentProbeResult, AgentTurnOutcome, AgentTurnRequest,
    NormalizedAgentEvent, ToolStatus, TurnUsage,
};
use crate::domain::{AgentStatus, ExecutionScope};
use async_trait::async_trait;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct ClaudeAdapter;

#[async_trait]
impl AgentAdapter for ClaudeAdapter {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult {
        let exe = match resolve_executable("claude", custom_path) {
            Ok(p) => p,
            Err(res) => return res,
        };

        let version = match run_quick_command(&exe, &["--version"]).await {
            Ok((true, out, _)) if !out.is_empty() => Some(out.lines().next().unwrap_or(&out).trim().to_string()),
            Ok((_, out, err)) => {
                let msg = if err.is_empty() { out } else { err };
                return AgentProbeResult {
                    status: AgentStatus::ConfigurationError,
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version: None,
                    authenticated: None,
                    message: Some(format!("Failed to run claude --version: {msg}")),
                };
            }
            Err(e) => {
                return AgentProbeResult {
                    status: AgentStatus::ConfigurationError,
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version: None,
                    authenticated: None,
                    message: Some(e),
                };
            }
        };

        match run_quick_command(&exe, &["auth", "status"]).await {
            Ok((_, out, err)) => {
                let raw = if out.is_empty() { &err } else { &out };
                if let Ok(val) = serde_json::from_str::<Value>(raw) {
                    let logged_in = val.get("loggedIn").and_then(Value::as_bool).unwrap_or(false);
                    let method = val.get("authMethod").and_then(Value::as_str).unwrap_or("none");
                    return AgentProbeResult {
                        status: if logged_in {
                            AgentStatus::Available
                        } else {
                            AgentStatus::AuthenticationRequired
                        },
                        executable_path: Some(exe.to_string_lossy().to_string()),
                        version,
                        authenticated: Some(logged_in),
                        message: Some(if logged_in {
                            format!("Connected ({method})")
                        } else {
                            "Claude authentication required (`claude auth login`).".to_string()
                        }),
                    };
                }
                AgentProbeResult {
                    status: AgentStatus::AuthenticationRequired,
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version,
                    authenticated: Some(false),
                    message: Some("Claude authentication needs attention.".to_string()),
                }
            }
            Err(e) => AgentProbeResult {
                status: AgentStatus::Unavailable,
                executable_path: Some(exe.to_string_lossy().to_string()),
                version,
                authenticated: None,
                message: Some(e),
            },
        }
    }

    async fn execute_turn(
        &self,
        req: AgentTurnRequest,
        cancel_token: CancellationToken,
        tx: mpsc::Sender<NormalizedAgentEvent>,
    ) -> Result<AgentTurnOutcome, AdapterError> {
        let mut cmd = Command::new(&req.executable_path);
        configure_process_group(&mut cmd);

        if let Some(ref root) = req.workspace_root {
            if root.is_dir() {
                cmd.current_dir(root);
            }
        }

        cmd.arg("-p")
            .arg("--output-format")
            .arg("stream-json")
            .arg("--verbose")
            .arg("--include-partial-messages");

        match req.permission_scope {
            ExecutionScope::ReadOnly => {
                cmd.arg("--permission-mode").arg("plan");
            }
            ExecutionScope::WorkspaceWrite => {
                cmd.arg("--permission-mode").arg("acceptEdits");
            }
        }

        if let Some(ref sid) = req.native_session_id {
            cmd.arg("--resume").arg(sid);
        }
        if let Some(ref model) = req.model_override {
            if !model.trim().is_empty() {
                cmd.arg("--model").arg(model.trim());
            }
        }

        cmd.arg(&req.prompt);

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn claude: {e}")))?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AdapterError::ExecutionFailed("Missing stdout pipe".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| AdapterError::ExecutionFailed("Missing stderr pipe".into()))?;

        let tx_err = tx.clone();
        let stderr_task = tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut collected = Vec::new();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim().to_string();
                if !trimmed.is_empty() {
                    collected.push(trimmed.clone());
                    let _ = tx_err
                        .send(NormalizedAgentEvent::StderrDiagnostic { line: trimmed })
                        .await;
                }
            }
            collected.join("\n")
        });

        let mut reader = BufReader::new(stdout).lines();
        let mut session_id = req.native_session_id.clone();
        let mut aggregated = String::new();
        let mut saw_stream_deltas = false;
        let mut error_msg: Option<String> = None;
        let mut turn_usage: Option<TurnUsage> = None;

        loop {
            tokio::select! {
                _ = cancel_token.cancelled() => {
                    kill_child_process_group(&mut child).await;
                    let _ = stderr_task.await;
                    return Err(AdapterError::Cancelled);
                }
                line_res = reader.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
                                continue;
                            };
                            if let Some(sid) = val.get("session_id").and_then(Value::as_str) {
                                if session_id.as_deref() != Some(sid) {
                                    session_id = Some(sid.to_string());
                                    let _ = tx.send(NormalizedAgentEvent::SessionBound {
                                        native_session_id: sid.to_string(),
                                    }).await;
                                }
                            }
                            let evt_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                            match evt_type {
                                "stream_event" => {
                                    if let Some(delta) = val.pointer("/event/delta") {
                                        if delta.get("type").and_then(Value::as_str) == Some("text_delta") {
                                            if let Some(text) = delta.get("text").and_then(Value::as_str) {
                                                saw_stream_deltas = true;
                                                aggregated.push_str(text);
                                                let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                                    text: text.to_string(),
                                                }).await;
                                            }
                                        }
                                    }
                                }
                                "assistant" => {
                                    if let Some(blocks) = val.pointer("/message/content").and_then(Value::as_array) {
                                        for block in blocks {
                                            match block.get("type").and_then(Value::as_str).unwrap_or("") {
                                                "text" if !saw_stream_deltas => {
                                                    if let Some(text) = block.get("text").and_then(Value::as_str) {
                                                        aggregated.push_str(text);
                                                        let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                                            text: text.to_string(),
                                                        }).await;
                                                    }
                                                }
                                                "tool_use" => {
                                                    let name = block.get("name").and_then(Value::as_str).unwrap_or("tool");
                                                    let _ = tx.send(NormalizedAgentEvent::ToolActivity {
                                                        tool_name: name.to_string(),
                                                        summary: format!("Using {name}"),
                                                        status: ToolStatus::Started,
                                                    }).await;
                                                }
                                                _ => {}
                                            }
                                        }
                                    }
                                }
                                "result" => {
                                    if let Some(u) = val.get("usage") {
                                        let input_tokens = u.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
                                        let output_tokens = u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
                                        if input_tokens + output_tokens > 0 {
                                            turn_usage = Some(TurnUsage {
                                                input_tokens,
                                                output_tokens,
                                                total_tokens: input_tokens + output_tokens,
                                                context_window: Some(200_000),
                                                quota_used_percent: None,
                                            });
                                        }
                                    }
                                    if val.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
                                        let msg = val.get("result").and_then(Value::as_str).unwrap_or("Claude execution failed");
                                        error_msg = Some(msg.to_string());
                                    } else if aggregated.is_empty() {
                                        if let Some(text) = val.get("result").and_then(Value::as_str) {
                                            aggregated.push_str(text);
                                            let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                                text: text.to_string(),
                                            }).await;
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            kill_child_process_group(&mut child).await;
                            let _ = stderr_task.await;
                            return Err(AdapterError::ExecutionFailed(format!("Stream error: {e}")));
                        }
                    }
                }
            }
        }

        let status = child
            .wait()
            .await
            .map_err(|e| AdapterError::ExecutionFailed(format!("Wait error: {e}")))?;
        let stderr_text = stderr_task.await.unwrap_or_default();

        if let Some(err) = error_msg {
            if err.to_lowercase().contains("login") || err.to_lowercase().contains("auth") {
                return Err(AdapterError::AuthRequired(err));
            }
            return Err(AdapterError::ExecutionFailed(err));
        }

        if !status.success() && aggregated.is_empty() {
            let detail = if stderr_text.is_empty() {
                format!("claude exited with status {status}")
            } else {
                stderr_text
            };
            if detail.to_lowercase().contains("login") || detail.to_lowercase().contains("auth") {
                return Err(AdapterError::AuthRequired(detail));
            }
            return Err(AdapterError::ExecutionFailed(detail));
        }

        let (clean_text, delegations) = extract_delegations(&aggregated);
        Ok(AgentTurnOutcome {
            final_text: clean_text,
            native_session_id: session_id,
            transport_used: "stream-json".to_string(),
            delegations,
            usage: turn_usage,
        })
    }
}
