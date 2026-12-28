use super::delegation_parser::extract_delegations;
use super::{
    configure_process_group, get_env_var, kill_child_process_group, resolve_executable,
    run_quick_command, AdapterError, AgentAdapter, AgentProbeResult, AgentTurnOutcome,
    AgentTurnRequest, NormalizedAgentEvent, ToolStatus, TurnUsage,
};
use crate::domain::{AgentStatus, ExecutionScope};
use async_trait::async_trait;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub struct GeminiAdapter;

pub fn is_agy_binary(exe: &Path) -> bool {
    exe.file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("agy") || s.eq_ignore_ascii_case("antigravity"))
        .unwrap_or(false)
}

fn gemini_settings_selected_auth_type() -> Option<String> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let raw = std::fs::read_to_string(home.join(".gemini/settings.json")).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.pointer("/security/auth/selectedType")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
}

/// Resolves the Gemini execution binary, preferring `gemini` CLI whenever an explicit
/// `GEMINI_API_KEY` / `GOOGLE_API_KEY` (or Vertex AI config) is available, and preferring
/// Antigravity CLI (`agy`) when relying on user account login (since Google migrated
/// consumer Gemini CLI `oauth-personal` login to Antigravity).
pub fn resolve_gemini_binary(custom_path: Option<&str>) -> Result<(PathBuf, bool), AgentProbeResult> {
    if let Some(custom) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let exe = resolve_executable("gemini", Some(custom))?;
        let is_agy = is_agy_binary(&exe);
        return Ok((exe, is_agy));
    }

    let has_api_key =
        get_env_var("GEMINI_API_KEY").is_some() || get_env_var("GOOGLE_API_KEY").is_some();
    let has_vertex = (get_env_var("GOOGLE_CLOUD_PROJECT").is_some()
        || get_env_var("GOOGLE_CLOUD_PROJECT_ID").is_some())
        && gemini_settings_selected_auth_type().as_deref() == Some("vertex-ai");

    if has_api_key || has_vertex {
        if let Ok(exe) = resolve_executable("gemini", None) {
            return Ok((exe, false));
        }
    }

    if let Ok(exe) = resolve_executable("agy", None) {
        return Ok((exe, true));
    }

    let exe = resolve_executable("gemini", None)?;
    let is_agy = is_agy_binary(&exe);
    Ok((exe, is_agy))
}

fn ensure_gemini_api_home() -> Option<PathBuf> {
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join("Library/Caches/com.synapse.desktop/gemini-cli-home"))
        .unwrap_or_else(|| std::env::temp_dir().join("synapse-gemini-api-home"));
    let gemini_dir = base.join(".gemini");
    std::fs::create_dir_all(&gemini_dir).ok()?;
    let settings_path = gemini_dir.join("settings.json");
    let desired = r#"{"security":{"auth":{"selectedType":"gemini-api-key"}}}"#;
    let needs_write = std::fs::read_to_string(&settings_path)
        .map(|c| !c.contains("gemini-api-key"))
        .unwrap_or(true);
    if needs_write {
        std::fs::write(&settings_path, desired).ok()?;
    }
    Some(base)
}

#[async_trait]
impl AgentAdapter for GeminiAdapter {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult {
        let (exe, is_agy) = match resolve_gemini_binary(custom_path) {
            Ok(pair) => pair,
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
                    message: Some(format!(
                        "خطا در اجرای {} --version: {msg}",
                        if is_agy { "agy" } else { "gemini" }
                    )),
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

        let auth_ok = if is_agy {
            has_agy_credentials()
        } else {
            has_gemini_credentials()
        };
        let status = if auth_ok {
            AgentStatus::Available
        } else {
            AgentStatus::AuthenticationRequired
        };
        let message = if is_agy {
            if auth_ok {
                Some("متصل از طریق Antigravity CLI (agy · stream-json)".to_string())
            } else {
                Some("احراز هویت Antigravity یافت نشد. دستور `agy` را در ترمینال اجرا و لاگین کنید.".to_string())
            }
        } else if auth_ok {
            if get_env_var("GEMINI_API_KEY").is_some() || get_env_var("GOOGLE_API_KEY").is_some() {
                Some("متصل از طریق GEMINI_API_KEY (stream-json)".to_string())
            } else {
                Some("متصل و آماده اجرا (Gemini CLI · stream-json)".to_string())
            }
        } else {
            Some("احراز هویت Gemini یافت نشد. `agy` را نصب/لاگین کنید یا `GEMINI_API_KEY` تنظیم نمایید.".to_string())
        };

        AgentProbeResult {
            status,
            executable_path: Some(exe.to_string_lossy().to_string()),
            version,
            authenticated: Some(auth_ok),
            message,
        }
    }

    async fn execute_turn(
        &self,
        req: AgentTurnRequest,
        cancel_token: CancellationToken,
        tx: mpsc::Sender<NormalizedAgentEvent>,
    ) -> Result<AgentTurnOutcome, AdapterError> {
        let first =
            execute_turn_once(req.clone(), cancel_token.clone(), tx.clone()).await;

        match first {
            Err(AdapterError::ExecutionFailed(ref msg))
                if is_agy_binary(&req.executable_path)
                    && !cancel_token.is_cancelled()
                    && is_agy_location_or_eligibility_error(msg)
                    && (get_env_var("GEMINI_API_KEY").is_some()
                        || get_env_var("GOOGLE_API_KEY").is_some()) =>
            {
                if let Ok(gemini_exe) = resolve_executable("gemini", None) {
                    let _ = tx
                        .send(NormalizedAgentEvent::ToolActivity {
                            tool_name: "fallback".to_string(),
                            summary: "محدودیت موقعیت Antigravity؛ استفاده خودکار از GEMINI_API_KEY"
                                .to_string(),
                            status: ToolStatus::Completed,
                        })
                        .await;
                    let mut fallback_req = req;
                    fallback_req.executable_path = gemini_exe;
                    fallback_req.native_session_id = None;
                    return execute_turn_once(fallback_req, cancel_token, tx).await;
                }
                first
            }
            other => other,
        }
    }
}

fn is_agy_location_or_eligibility_error(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    lower.contains("not currently available in your location")
        || lower.contains("not eligible")
        || msg.contains("موقعیت جغرافیایی")
}

async fn execute_turn_once(
    req: AgentTurnRequest,
    cancel_token: CancellationToken,
    tx: mpsc::Sender<NormalizedAgentEvent>,
) -> Result<AgentTurnOutcome, AdapterError> {
        let is_agy = is_agy_binary(&req.executable_path);
        let mut cmd = Command::new(&req.executable_path);
        configure_process_group(&mut cmd);

        if let Some(ref root) = req.workspace_root {
            if root.is_dir() {
                cmd.current_dir(root);
            }
        }

        if is_agy {
            if let Some(ref session_id) = req.native_session_id {
                cmd.arg("--conversation").arg(session_id);
            }
            cmd.arg("--mode")
                .arg("auto")
                .arg("--output-format")
                .arg("stream-json");
            if req.permission_scope == ExecutionScope::WorkspaceWrite {
                cmd.arg("--dangerously-skip-permissions");
            }
            if let Some(ref model) = req.model_override {
                if let Some(mapped) = map_model_for_agy(model) {
                    cmd.arg("--model").arg(mapped);
                }
            }
            cmd.arg("-p").arg(&req.prompt);
        } else {
            let has_api_key = get_env_var("GEMINI_API_KEY").is_some()
                || get_env_var("GOOGLE_API_KEY").is_some();
            if has_api_key
                && gemini_settings_selected_auth_type().as_deref() != Some("gemini-api-key")
            {
                if let Some(api_home) = ensure_gemini_api_home() {
                    cmd.env("GEMINI_CLI_HOME", api_home);
                    cmd.env("GEMINI_CLI_TRUST_WORKSPACE", "true");
                    cmd.arg("--skip-trust");
                }
            }

            if let Some(ref session_id) = req.native_session_id {
                cmd.arg("--resume").arg(session_id);
            }

            let approval_mode = match req.permission_scope {
                ExecutionScope::ReadOnly => "plan",
                ExecutionScope::WorkspaceWrite => "auto_edit",
            };

            cmd.arg("--approval-mode")
                .arg(approval_mode)
                .arg("--output-format")
                .arg("stream-json");

            let effective_model = req
                .model_override
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty());

            match effective_model {
                Some(m)
                    if !m.eq_ignore_ascii_case("auto")
                        && !m.eq_ignore_ascii_case("default")
                        && !m.contains("helium")
                        && !m.contains("hydrogen") =>
                {
                    cmd.arg("--model").arg(m);
                }
                _ if has_api_key => {
                    // Gemini CLI's auto router defaults to gemini-3.1-pro, which has limit: 0 on AI Studio Free Tier.
                    cmd.arg("--model").arg("gemini-2.5-flash");
                }
                _ => {}
            }

            cmd.arg("-p").arg(&req.prompt);
        }

        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn gemini: {e}")))?;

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
        let mut result_error: Option<String> = None;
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
                            let trimmed = line.trim();
                            if !trimmed.starts_with('{') {
                                continue;
                            }
                            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                                if is_agy {
                                    handle_agy_json_line(
                                        &val,
                                        &mut session_id,
                                        &mut aggregated,
                                        &mut result_error,
                                        &mut turn_usage,
                                        &tx,
                                    )
                                    .await;
                                } else {
                                    handle_gemini_json_line(
                                        &val,
                                        &mut session_id,
                                        &mut aggregated,
                                        &mut result_error,
                                        &mut turn_usage,
                                        &tx,
                                    )
                                    .await;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            kill_child_process_group(&mut child).await;
                            let _ = stderr_task.await;
                            return Err(AdapterError::ExecutionFailed(format!("Stream read error: {e}")));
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

        if cancel_token.is_cancelled() {
            return Err(AdapterError::Cancelled);
        }

        if let Some(err_msg) = result_error {
            let enriched = enrich_gemini_error(&err_msg, &stderr_text);
            if is_auth_error(&enriched) {
                return Err(AdapterError::AuthRequired(enriched));
            }
            return Err(AdapterError::ExecutionFailed(enriched));
        }

        if !status.success() && aggregated.is_empty() {
            let detail = if stderr_text.is_empty() {
                format!("gemini exited with status {status}")
            } else {
                stderr_text.clone()
            };
            let enriched = enrich_gemini_error(&detail, &stderr_text);
            if is_auth_error(&enriched) {
                return Err(AdapterError::AuthRequired(enriched));
            }
            return Err(AdapterError::ExecutionFailed(enriched));
        }

        if aggregated.trim().is_empty() && !stderr_text.trim().is_empty() {
            let enriched = enrich_gemini_error(&stderr_text, &stderr_text);
            if is_auth_error(&enriched) {
                return Err(AdapterError::AuthRequired(enriched));
            }
            return Err(AdapterError::ExecutionFailed(enriched));
        }

        let (clean_text, delegations) = extract_delegations(&aggregated);
        Ok(AgentTurnOutcome {
            final_text: clean_text,
            native_session_id: session_id,
            transport_used: if is_agy {
                "agy stream-json".to_string()
            } else {
                "stream-json".to_string()
            },
            delegations,
            usage: turn_usage,
        })
}

fn map_model_for_agy(model: &str) -> Option<&str> {
    let trimmed = model.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("auto")
        || trimmed.eq_ignore_ascii_case("default")
    {
        return None;
    }
    if trimmed.starts_with("gemini-") && trimmed.contains("flash") {
        return Some("gemini-helium-low");
    }
    if trimmed.starts_with("gemini-") && trimmed.contains("pro") {
        return Some("gemini-helium-high");
    }
    Some(trimmed)
}

async fn handle_agy_json_line(
    val: &Value,
    session_id: &mut Option<String>,
    aggregated: &mut String,
    result_error: &mut Option<String>,
    turn_usage: &mut Option<TurnUsage>,
    tx: &mpsc::Sender<NormalizedAgentEvent>,
) {
    let evt = val.get("event").and_then(Value::as_str).unwrap_or("");
    match evt {
        "init" => {
            if let Some(sid) = val
                .get("conversation_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                *session_id = Some(sid.to_string());
                let _ = tx
                    .send(NormalizedAgentEvent::SessionBound {
                        native_session_id: sid.to_string(),
                    })
                    .await;
            }
        }
        "step_update" => {
            let Some(su) = val.get("step_update") else {
                return;
            };
            if session_id.is_none() {
                if let Some(sid) = su
                    .get("conversation_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    *session_id = Some(sid.to_string());
                    let _ = tx
                        .send(NormalizedAgentEvent::SessionBound {
                            native_session_id: sid.to_string(),
                        })
                        .await;
                }
            }
            let step_type = su.get("step_type").and_then(Value::as_str).unwrap_or("");
            let state = su.get("state").and_then(Value::as_str).unwrap_or("");

            if step_type == "agent_response" {
                if let Some(delta) = su.get("text_delta").and_then(Value::as_str) {
                    if !delta.is_empty() {
                        aggregated.push_str(delta);
                        let _ = tx
                            .send(NormalizedAgentEvent::TextDelta {
                                text: delta.to_string(),
                            })
                            .await;
                    }
                }
            } else if step_type == "tool" {
                let tool_name = su
                    .get("tool_name")
                    .or_else(|| su.pointer("/tool_info/name"))
                    .and_then(Value::as_str)
                    .unwrap_or("tool")
                    .to_string();
                let detail = su
                    .pointer("/tool_info/parameters")
                    .and_then(|p| {
                        p.get("CommandLine")
                            .or_else(|| p.get("Path"))
                            .or_else(|| p.get("path"))
                            .or_else(|| p.get("query"))
                            .and_then(Value::as_str)
                    })
                    .map(|d| format!("{tool_name}: {d}"))
                    .unwrap_or_else(|| tool_name.clone());
                let status = match state {
                    "ERROR" | "FAILED" => ToolStatus::Failed,
                    "DONE" => ToolStatus::Completed,
                    _ => ToolStatus::Started,
                };
                let _ = tx
                    .send(NormalizedAgentEvent::ToolActivity {
                        tool_name,
                        summary: detail,
                        status,
                    })
                    .await;
            }

            if let Some(usage_val) = su.get("usage") {
                if let Some(parsed) = parse_agy_usage(usage_val) {
                    *turn_usage = Some(parsed);
                }
            }
        }
        "result" => {
            let Some(res) = val.get("result") else {
                return;
            };
            if let Some(sid) = res
                .get("conversation_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                *session_id = Some(sid.to_string());
            }
            if let Some(usage_val) = res.get("usage") {
                if let Some(parsed) = parse_agy_usage(usage_val) {
                    *turn_usage = Some(parsed);
                }
            }
            let status_str = res.get("status").and_then(Value::as_str).unwrap_or("SUCCESS");
            if status_str.eq_ignore_ascii_case("ERROR")
                || status_str.eq_ignore_ascii_case("FAILED")
            {
                let msg = res
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("Antigravity CLI execution failed")
                    .to_string();
                *result_error = Some(msg);
            } else if aggregated.is_empty() {
                if let Some(resp) = res.get("response").and_then(Value::as_str) {
                    if !resp.trim().is_empty() {
                        aggregated.push_str(resp);
                        let _ = tx
                            .send(NormalizedAgentEvent::TextDelta {
                                text: resp.to_string(),
                            })
                            .await;
                    }
                }
                if aggregated.is_empty() {
                    if let Some(denied) = res.get("denied_actions").and_then(Value::as_array) {
                        if !denied.is_empty() {
                            let names: Vec<String> = denied
                                .iter()
                                .filter_map(|d| {
                                    d.get("display_name")
                                        .or_else(|| d.get("action"))
                                        .and_then(Value::as_str)
                                        .map(ToString::to_string)
                                })
                                .collect();
                            *result_error = Some(format!(
                                "اجرای ابزار در حالت headless رد شد ({}). دسترسی Edit را بررسی کنید.",
                                names.join(", ")
                            ));
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

fn parse_agy_usage(val: &Value) -> Option<TurnUsage> {
    let input_tokens = val.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
    let output_tokens = val.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
    let total_tokens = val
        .get("total_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(input_tokens + output_tokens);
    if total_tokens <= 0 {
        return None;
    }
    Some(TurnUsage {
        input_tokens,
        output_tokens,
        total_tokens,
        context_window: Some(1_048_576),
        quota_used_percent: None,
    })
}

async fn handle_gemini_json_line(
    val: &Value,
    session_id: &mut Option<String>,
    aggregated: &mut String,
    result_error: &mut Option<String>,
    turn_usage: &mut Option<TurnUsage>,
    tx: &mpsc::Sender<NormalizedAgentEvent>,
) {
    let evt_type = val.get("type").and_then(Value::as_str).unwrap_or("");
    match evt_type {
        "init" => {
            if let Some(sid) = val.get("session_id").and_then(Value::as_str) {
                *session_id = Some(sid.to_string());
                let _ = tx
                    .send(NormalizedAgentEvent::SessionBound {
                        native_session_id: sid.to_string(),
                    })
                    .await;
            }
        }
        "message" => {
            let role = val.get("role").and_then(Value::as_str).unwrap_or("");
            if role == "assistant" {
                if let Some(content) = val.get("content").and_then(Value::as_str) {
                    let is_delta = val.get("delta").and_then(Value::as_bool).unwrap_or(false);
                    if is_delta {
                        aggregated.push_str(content);
                        let _ = tx
                            .send(NormalizedAgentEvent::TextDelta {
                                text: content.to_string(),
                            })
                            .await;
                    } else if aggregated.is_empty() {
                        aggregated.push_str(content);
                        let _ = tx
                            .send(NormalizedAgentEvent::TextDelta {
                                text: content.to_string(),
                            })
                            .await;
                    }
                }
            }
        }
        "tool_use" => {
            let tool_name = val
                .get("tool_name")
                .or_else(|| val.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let detail = val
                .get("parameters")
                .and_then(|p| {
                    p.get("file_path")
                        .or_else(|| p.get("path"))
                        .or_else(|| p.get("pattern"))
                        .or_else(|| p.get("command"))
                        .or_else(|| p.get("query"))
                        .or_else(|| p.get("title"))
                        .and_then(Value::as_str)
                })
                .map(|d| format!("{tool_name}: {d}"))
                .unwrap_or_else(|| format!("Running {tool_name}"));
            let _ = tx
                .send(NormalizedAgentEvent::ToolActivity {
                    tool_name,
                    summary: detail,
                    status: ToolStatus::Started,
                })
                .await;
        }
        "tool_result" => {
            let tool_name = val
                .get("tool_name")
                .or_else(|| val.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let status_str = val.get("status").and_then(Value::as_str).unwrap_or("success");
            let status = if status_str == "error" {
                ToolStatus::Failed
            } else {
                ToolStatus::Completed
            };
            let _ = tx
                .send(NormalizedAgentEvent::ToolActivity {
                    tool_name: tool_name.clone(),
                    summary: format!("{tool_name}: {status_str}"),
                    status,
                })
                .await;
        }
        "error" => {
            let msg = val
                .get("message")
                .or_else(|| val.get("error").and_then(|e| e.get("message")))
                .and_then(Value::as_str)
                .unwrap_or("Unknown Gemini CLI error")
                .to_string();
            *result_error = Some(msg);
        }
        "result" => {
            if let Some(stats) = val.get("stats") {
                let input_tokens = stats.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
                let output_tokens = stats.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
                let total_tokens = stats
                    .get("total_tokens")
                    .and_then(Value::as_i64)
                    .unwrap_or(input_tokens + output_tokens);
                if total_tokens > 0 {
                    let usage = TurnUsage {
                        input_tokens,
                        output_tokens,
                        total_tokens,
                        context_window: Some(1_048_576),
                        quota_used_percent: None,
                    };
                    *turn_usage = Some(usage);
                }
            }
            let status_str = val.get("status").and_then(Value::as_str).unwrap_or("success");
            if status_str == "error" {
                let msg = val
                    .get("error")
                    .and_then(|e| e.get("message").or_else(|| Some(e)))
                    .and_then(Value::as_str)
                    .unwrap_or("Gemini execution failed")
                    .to_string();
                *result_error = Some(msg);
            }
        }
        _ => {}
    }
}

fn has_agy_credentials() -> bool {
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        if home.join(".gemini/antigravity-cli/jetski_state.pbtxt").is_file()
            || home.join(".gemini/antigravity/antigravity_state.pbtxt").is_file()
            || home.join(".gemini/antigravity/oauth_creds.json").is_file()
        {
            return true;
        }
    }
    false
}

fn has_gemini_credentials() -> bool {
    if get_env_var("GEMINI_API_KEY").is_some()
        || get_env_var("GOOGLE_API_KEY").is_some()
        || get_env_var("GOOGLE_CLOUD_PROJECT").is_some()
        || get_env_var("GOOGLE_CLOUD_PROJECT_ID").is_some()
    {
        return true;
    }

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let oauth = home.join(".gemini/oauth_creds.json");
        let accounts = home.join(".gemini/google_accounts.json");
        if oauth.is_file() || accounts.is_file() {
            return true;
        }
    }
    false
}

fn enrich_gemini_error(base_msg: &str, stderr_text: &str) -> String {
    let report_msg = extract_report_error(stderr_text).or_else(|| extract_report_error(base_msg));
    let combined = report_msg.as_deref().unwrap_or(base_msg);
    let lower = combined.to_lowercase();

    if lower.contains("not currently available in your location") || lower.contains("not eligible") {
        return format!(
            "اکانت یا موقعیت جغرافیایی فعلی برای Antigravity در دسترس نیست ({combined}). وضعیت VPN را بررسی کنید یا از `gemini` با `GEMINI_API_KEY` استفاده نمایید."
        );
    }
    if lower.contains("no longer supported") || lower.contains("for individuals") {
        return format!(
            "لاگین قدیمی Gemini CLI برای اکانت شخصی غیرفعال و به Antigravity منتقل شده است. از Antigravity CLI (`agy`) یا `GEMINI_API_KEY` (گزینه ۲ در `gemini`) استفاده کنید ({combined})."
        );
    }
    if lower.contains("limit: 0") || lower.contains("free_tier") {
        return format!(
            "مدل انتخاب‌شده در پلن رایگان AI Studio سهمیه ندارد (`limit: 0`). در تنظیمات مدل را روی `gemini-2.5-flash` یا `gemini-3.5-flash-lite` قرار دهید ({combined})."
        );
    }
    if lower.contains("exhausted your daily quota") || lower.contains("quota") {
        return format!(
            "سهمیه روزانه این مدل Gemini به پایان رسیده است ({combined}). در تنظیمات مدل را روی `gemini-2.5-flash` یا `gemini-3.5-flash-lite` تغییر دهید."
        );
    }
    if lower.contains("api key not valid") || lower.contains("api_key_invalid") {
        return format!(
            "کلید API جمینای معتبر نیست یا ارسال نشده است ({combined})."
        );
    }
    if let Some(detail) = report_msg {
        return detail;
    }
    base_msg.to_string()
}

fn extract_report_error(text: &str) -> Option<String> {
    let marker = "Full report available at:";
    let idx = text.find(marker)?;
    let rest = text[idx + marker.len()..].trim_start();
    let path_str = rest.split_whitespace().next()?;
    let raw = std::fs::read_to_string(path_str).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    val.pointer("/error/message")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
}

fn is_auth_error(msg: &str) -> bool {
    let lower = msg.to_lowercase();
    lower.contains("unauthenticated")
        || lower.contains("not logged in")
        || lower.contains("api key")
        || lower.contains("oauth")
        || lower.contains("401")
}
