use super::delegation_parser::extract_delegations;
use super::{
    configure_process_group, get_env_var, kill_child_process_group, resolve_executable,
    run_quick_command, AdapterError, AgentAdapter, AgentProbeResult, AgentTurnOutcome,
    AgentTurnRequest, NormalizedAgentEvent, ToolStatus, TurnUsage,
};
use crate::domain::{AgentStatus, ExecutionScope};
use async_trait::async_trait;
use serde_json::Value;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct CursorAdapter;

#[async_trait]
impl AgentAdapter for CursorAdapter {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult {
        let exe = match resolve_executable("cursor-agent", custom_path) {
            Ok(p) => p,
            Err(res) => return res,
        };

        let version = match run_quick_command(&exe, &["--version"]).await {
            Ok((true, out, _)) if !out.is_empty() => {
                // cursor-agent --version may print a tip line before the version line
                let v = out
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !l.starts_with("Tip:"))
                    .last()
                    .unwrap_or(&out)
                    .to_string();
                Some(v)
            }
            Ok((_, out, err)) => {
                let msg = if err.is_empty() { out } else { err };
                return AgentProbeResult {
                    status: AgentStatus::ConfigurationError,
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version: None,
                    authenticated: None,
                    message: Some(format!("Failed to run cursor-agent --version: {msg}")),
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

        if get_env_var("CURSOR_API_KEY").is_some() {
            return AgentProbeResult {
                status: AgentStatus::Available,
                executable_path: Some(exe.to_string_lossy().to_string()),
                version,
                authenticated: Some(true),
                message: Some("Connected with CURSOR_API_KEY".to_string()),
            };
        }

        match run_quick_command(&exe, &["status"]).await {
            Ok((ok, out, err)) => {
                let combined = format!("{out} {err}").trim().to_string();
                let lower = combined.to_lowercase();
                let logged_in = ok
                    && !lower.contains("not logged in")
                    && !lower.contains("authentication required");
                AgentProbeResult {
                    status: if logged_in {
                        AgentStatus::Available
                    } else {
                        AgentStatus::AuthenticationRequired
                    },
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version,
                    authenticated: Some(logged_in),
                    message: Some(if logged_in {
                        if combined.is_empty() {
                            "Connected & ready (Cursor Agent)".to_string()
                        } else {
                            combined
                        }
                    } else {
                        "Cursor authentication required (`cursor-agent login` or `CURSOR_API_KEY`).".to_string()
                    }),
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

        cmd.arg("-p")
            .arg("--output-format")
            .arg("stream-json")
            .arg("--stream-partial-output")
            .arg("--trust");

        if let Some(ref root) = req.workspace_root {
            if root.is_dir() {
                cmd.current_dir(root);
                cmd.arg("--workspace").arg(root);
            }
        }

        if req.permission_scope == ExecutionScope::ReadOnly {
            cmd.arg("--mode").arg("plan");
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
            .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn cursor-agent: {e}")))?;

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
                            if let Some(sid) = val
                                .get("session_id")
                                .or_else(|| val.get("chat_id"))
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                            {
                                if session_id.as_deref() != Some(sid) {
                                    session_id = Some(sid.to_string());
                                    let _ = tx.send(NormalizedAgentEvent::SessionBound {
                                        native_session_id: sid.to_string(),
                                    }).await;
                                }
                            }
                            let evt_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                            match evt_type {
                                "assistant" => {
                                    if let Some(text) = val
                                        .pointer("/message/content/0/text")
                                        .or_else(|| val.get("text"))
                                        .and_then(Value::as_str)
                                    {
                                        aggregated.push_str(text);
                                        let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                            text: text.to_string(),
                                        }).await;
                                    }
                                }
                                "tool_call" => {
                                    let name = val.get("subtype").and_then(Value::as_str).unwrap_or("tool");
                                    let _ = tx.send(NormalizedAgentEvent::ToolActivity {
                                        tool_name: name.to_string(),
                                        summary: format!("Cursor tool: {name}"),
                                        status: ToolStatus::Completed,
                                    }).await;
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
                                                context_window: None,
                                                quota_used_percent: None,
                                            });
                                        }
                                    }
                                    if val.get("is_error").and_then(Value::as_bool).unwrap_or(false) {
                                        let msg = val.get("result").and_then(Value::as_str).unwrap_or("Cursor Agent error");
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
            if err.to_lowercase().contains("authentication required") || err.to_lowercase().contains("login") {
                return Err(AdapterError::AuthRequired(err));
            }
            return Err(AdapterError::ExecutionFailed(err));
        }

        if !status.success() && aggregated.is_empty() {
            let detail = if stderr_text.is_empty() {
                format!("cursor-agent exited with status {status}")
            } else {
                stderr_text
            };
            if detail.to_lowercase().contains("authentication required") || detail.to_lowercase().contains("login") {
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
