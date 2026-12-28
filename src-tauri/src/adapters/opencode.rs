use super::delegation_parser::extract_delegations;
use super::{
    configure_process_group, get_env_var, kill_child_process_group, resolve_executable,
    run_quick_command, AdapterError, AgentAdapter, AgentProbeResult, AgentTurnOutcome,
    AgentTurnRequest, NormalizedAgentEvent, ToolStatus, TurnUsage,
};
use crate::domain::AgentStatus;
use async_trait::async_trait;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct OpenCodeAdapter;

#[async_trait]
impl AgentAdapter for OpenCodeAdapter {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult {
        let exe = match resolve_executable("opencode", custom_path) {
            Ok(p) => p,
            Err(res) => return res,
        };

        let version = match run_quick_command(&exe, &["--version"]).await {
            Ok((true, out, _)) if !out.is_empty() => {
                Some(out.lines().next().unwrap_or(&out).trim().to_string())
            }
            Ok((_, out, err)) => {
                let msg = if err.is_empty() { out } else { err };
                return AgentProbeResult {
                    status: AgentStatus::ConfigurationError,
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version: None,
                    authenticated: None,
                    message: Some(format!("Failed to run opencode --version: {msg}")),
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

        let auth_ok = has_opencode_credentials(&exe).await;
        AgentProbeResult {
            status: if auth_ok {
                AgentStatus::Available
            } else {
                AgentStatus::AuthenticationRequired
            },
            executable_path: Some(exe.to_string_lossy().to_string()),
            version,
            authenticated: Some(auth_ok),
            message: Some(if auth_ok {
                "Connected & ready (OpenCode Run JSON)".to_string()
            } else {
                "OpenCode authentication not found (`opencode auth login` or provider API key).".to_string()
            }),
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

        cmd.arg("run").arg("--format").arg("json");

        if let Some(ref sid) = req.native_session_id {
            cmd.arg("--session").arg(sid);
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
            .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn opencode: {e}")))?;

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
                            if let Some(sid) = val.get("sessionID").or_else(|| val.get("session_id")).and_then(Value::as_str) {
                                if session_id.as_deref() != Some(sid) {
                                    session_id = Some(sid.to_string());
                                    let _ = tx.send(NormalizedAgentEvent::SessionBound {
                                        native_session_id: sid.to_string(),
                                    }).await;
                                }
                            }
                            let evt_type = val.get("type").and_then(Value::as_str).unwrap_or("");
                            match evt_type {
                                "text" => {
                                    if let Some(text) = val.pointer("/part/text").or_else(|| val.get("text")).and_then(Value::as_str) {
                                        aggregated.push_str(text);
                                        let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                            text: text.to_string(),
                                        }).await;
                                    }
                                }
                                "tool_use" => {
                                    let name = val.pointer("/part/tool").or_else(|| val.get("tool")).and_then(Value::as_str).unwrap_or("tool");
                                    let _ = tx.send(NormalizedAgentEvent::ToolActivity {
                                        tool_name: name.to_string(),
                                        summary: format!("OpenCode tool: {name}"),
                                        status: ToolStatus::Completed,
                                    }).await;
                                }
                                "step_finish" => {
                                    if let Some(tokens) = val.pointer("/part/tokens") {
                                        let input_tokens = tokens.get("input").and_then(Value::as_i64).unwrap_or(0);
                                        let output_tokens = tokens.get("output").and_then(Value::as_i64).unwrap_or(0);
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
                                }
                                "error" => {
                                    let msg = val.pointer("/error/data/message")
                                        .or_else(|| val.pointer("/error/message"))
                                        .or_else(|| val.get("message"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("OpenCode execution error");
                                    error_msg = Some(msg.to_string());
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
            return Err(AdapterError::ExecutionFailed(err));
        }

        if !status.success() && aggregated.is_empty() {
            let detail = if stderr_text.is_empty() {
                format!("opencode exited with status {status}")
            } else {
                stderr_text
            };
            return Err(AdapterError::ExecutionFailed(detail));
        }

        let (clean_text, delegations) = extract_delegations(&aggregated);
        Ok(AgentTurnOutcome {
            final_text: clean_text,
            native_session_id: session_id,
            transport_used: "run-json".to_string(),
            delegations,
            usage: turn_usage,
        })
    }
}

async fn has_opencode_credentials(exe: &std::path::Path) -> bool {
    for env_key in [
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "GEMINI_API_KEY",
        "OPENROUTER_API_KEY",
        "XAI_API_KEY",
    ] {
        if get_env_var(env_key).is_some() {
            return true;
        }
    }

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if home.join(".local/share/opencode/auth.json").is_file() {
            return true;
        }
    }

    if let Ok((true, out, _)) = run_quick_command(exe, &["auth", "list"]).await {
        if !out.trim().is_empty() && !out.to_lowercase().contains("no credentials") {
            return true;
        }
    }
    false
}
