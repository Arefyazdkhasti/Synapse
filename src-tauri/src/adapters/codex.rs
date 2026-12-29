use super::delegation_parser::extract_delegations;
use super::{
    configure_process_group, kill_child_process_group, resolve_executable, run_quick_command,
    AdapterApprovalRequest, AdapterError, AgentAdapter, AgentProbeResult, AgentTurnOutcome,
    AgentTurnRequest, NormalizedAgentEvent, ToolStatus, TurnUsage,
};
use crate::domain::{AgentStatus, CommandApprovalDecision, ExecutionScope};
use async_trait::async_trait;
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

pub struct CodexAdapter;

#[async_trait]
impl AgentAdapter for CodexAdapter {
    async fn probe(&self, custom_path: Option<&str>) -> AgentProbeResult {
        let exe = match resolve_executable("codex", custom_path) {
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
                    message: Some(format!("Failed to run codex --version: {msg}")),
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

        match run_quick_command(&exe, &["login", "status"]).await {
            Ok((ok, out, err)) => {
                let combined = format!("{out} {err}").trim().to_string();
                let logged_in = ok
                    && (combined.to_lowercase().contains("logged in")
                        || !combined.to_lowercase().contains("not logged"));
                AgentProbeResult {
                    status: if logged_in {
                        AgentStatus::Available
                    } else {
                        AgentStatus::AuthenticationRequired
                    },
                    executable_path: Some(exe.to_string_lossy().to_string()),
                    version,
                    authenticated: Some(logged_in),
                    message: Some(if combined.is_empty() {
                        "App Server ready".to_string()
                    } else {
                        combined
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
        match execute_via_app_server(&req, cancel_token.clone(), tx.clone()).await {
            Ok(outcome) => Ok(outcome),
            Err(AdapterError::Cancelled) => Err(AdapterError::Cancelled),
            Err(AdapterError::AuthRequired(msg)) => Err(AdapterError::AuthRequired(msg)),
            Err(app_server_err) => {
                // Only fall back to `codex exec --json` on transport/handshake failures;
                // if the turn itself returned a provider error, surface it directly.
                let err_str = app_server_err.to_string();
                if err_str.contains("model") || err_str.contains("not supported") {
                    return Err(app_server_err);
                }
                let _ = tx
                    .send(NormalizedAgentEvent::StderrDiagnostic {
                        line: format!("App Server fallback to codex exec --json: {err_str}"),
                    })
                    .await;
                execute_via_codex_exec(&req, cancel_token, tx).await
            }
        }
    }
}

async fn execute_via_app_server(
    req: &AgentTurnRequest,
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
    cmd.arg("app-server")
        .arg("--listen")
        .arg("stdio://")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn codex app-server: {e}")))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AdapterError::ExecutionFailed("Missing app-server stdin".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AdapterError::ExecutionFailed("Missing app-server stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AdapterError::ExecutionFailed("Missing app-server stderr".into()))?;

    let tx_err = tx.clone();
    let _stderr_task = tokio::spawn(async move {
        let mut lines = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim().to_string();
            if !trimmed.is_empty() {
                let _ = tx_err
                    .send(NormalizedAgentEvent::StderrDiagnostic { line: trimmed })
                    .await;
            }
        }
    });

    let mut reader = BufReader::new(stdout).lines();

    // 1. Initialize handshake
    send_rpc(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "clientInfo": { "name": "synapse", "version": "0.1.0" } }
        }),
    )
    .await?;

    wait_for_rpc_id(&mut reader, 1, &cancel_token, &mut child).await?;
    send_rpc(
        &mut stdin,
        &json!({ "jsonrpc": "2.0", "method": "initialized" }),
    )
    .await?;

    // 2. Start or resume thread
    let (sandbox_mode, approval_policy, approvals_reviewer) = match req.permission_scope {
        ExecutionScope::ReadOnly => ("read-only", "never", None),
        ExecutionScope::WorkspaceWrite => ("workspace-write", "on-request", Some("user")),
    };

    let cwd_str = req
        .workspace_root
        .as_ref()
        .map(|p| p.to_string_lossy().to_string());

    let thread_req = if let Some(ref existing_tid) = req.native_session_id {
        let mut params = json!({
            "threadId": existing_tid,
            "sandbox": sandbox_mode,
            "approvalPolicy": approval_policy
        });
        if let Some(rev) = approvals_reviewer {
            params["approvalsReviewer"] = json!(rev);
        }
        if let Some(ref c) = cwd_str {
            params["cwd"] = json!(c);
        }
        if let Some(ref m) = req.model_override {
            if !m.trim().is_empty() {
                params["model"] = json!(m.trim());
            }
        }
        json!({ "jsonrpc": "2.0", "id": 2, "method": "thread/resume", "params": params })
    } else {
        let mut params = json!({
            "sandbox": sandbox_mode,
            "approvalPolicy": approval_policy
        });
        if let Some(rev) = approvals_reviewer {
            params["approvalsReviewer"] = json!(rev);
        }
        if let Some(ref c) = cwd_str {
            params["cwd"] = json!(c);
        }
        if let Some(ref m) = req.model_override {
            if !m.trim().is_empty() {
                params["model"] = json!(m.trim());
            }
        }
        json!({ "jsonrpc": "2.0", "id": 2, "method": "thread/start", "params": params })
    };

    send_rpc(&mut stdin, &thread_req).await?;
    let thread_resp = wait_for_rpc_id(&mut reader, 2, &cancel_token, &mut child).await?;
    if let Some(err) = thread_resp.get("error") {
        kill_child_process_group(&mut child).await;
        return Err(AdapterError::ExecutionFailed(err.to_string()));
    }

    let thread_id = thread_resp
        .pointer("/result/thread/id")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or_else(|| req.native_session_id.clone())
        .ok_or_else(|| AdapterError::ExecutionFailed("Missing thread id from app-server".into()))?;

    let _ = tx
        .send(NormalizedAgentEvent::SessionBound {
            native_session_id: thread_id.clone(),
        })
        .await;

    // 3. Start turn
    send_rpc(
        &mut stdin,
        &json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "turn/start",
            "params": {
                "threadId": thread_id,
                "input": [{ "type": "text", "text": req.prompt }]
            }
        }),
    )
    .await?;

    let mut aggregated = String::new();
    let mut active_turn_id: Option<String> = None;
    let mut completed_error: Option<String> = None;
    let mut turn_usage: Option<TurnUsage> = None;
    let mut latest_quota: Option<f64> = None;
    let (reply_tx, mut reply_rx) =
        mpsc::channel::<(Value, String, Value, CommandApprovalDecision)>(16);

    loop {
        tokio::select! {
            _ = cancel_token.cancelled() => {
                if let Some(ref turn_id) = active_turn_id {
                    let _ = send_rpc(&mut stdin, &json!({
                        "jsonrpc": "2.0",
                        "id": 4,
                        "method": "turn/interrupt",
                        "params": { "threadId": thread_id, "turnId": turn_id }
                    })).await;
                }
                kill_child_process_group(&mut child).await;
                return Err(AdapterError::Cancelled);
            }
            Some((req_id, method, orig_params, decision)) = reply_rx.recv() => {
                let result_payload = build_approval_rpc_result(&method, &orig_params, decision);
                let _ = send_rpc(
                    &mut stdin,
                    &json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": result_payload,
                    }),
                )
                .await;
            }
            line_res = reader.next_line() => {
                match line_res {
                    Ok(Some(line)) => {
                        let Ok(val) = serde_json::from_str::<Value>(line.trim()) else {
                            continue;
                        };
                        if val.get("id").and_then(Value::as_i64) == Some(3) {
                            if let Some(err) = val.get("error") {
                                kill_child_process_group(&mut child).await;
                                return Err(AdapterError::ExecutionFailed(err.to_string()));
                            }
                            if let Some(tid) = val.pointer("/result/turn/id").and_then(Value::as_str) {
                                active_turn_id = Some(tid.to_string());
                            }
                            continue;
                        }
                        let method = val.get("method").and_then(Value::as_str).unwrap_or("");

                        // Handle incoming JSON-RPC ServerRequests (have both `id` and `method`)
                        if let Some(req_id) = val.get("id").filter(|id| !id.is_null()) {
                            let params = val.get("params").cloned().unwrap_or_else(|| json!({}));
                            if let Some(parsed_req) = parse_server_approval_request(method, &params) {
                                let (resp_tx, resp_rx) = oneshot::channel::<CommandApprovalDecision>();
                                let _ = tx
                                    .send(NormalizedAgentEvent::ApprovalRequested(AdapterApprovalRequest {
                                        kind: parsed_req.kind,
                                        command: parsed_req.command,
                                        cwd: parsed_req.cwd,
                                        reason: parsed_req.reason,
                                        network_host: parsed_req.network_host,
                                        respond_tx: resp_tx,
                                    }))
                                    .await;

                                let r_tx = reply_tx.clone();
                                let req_id_clone = req_id.clone();
                                let method_owned = method.to_string();
                                tokio::spawn(async move {
                                    let decision = resp_rx.await.unwrap_or(CommandApprovalDecision::Decline);
                                    let _ = r_tx.send((req_id_clone, method_owned, params, decision)).await;
                                });
                            } else {
                                let _ = send_rpc(
                                    &mut stdin,
                                    &json!({
                                        "jsonrpc": "2.0",
                                        "id": req_id,
                                        "error": {
                                            "code": -32601,
                                            "message": format!("Interactive server request `{method}` is not supported")
                                        }
                                    }),
                                )
                                .await;
                            }
                            continue;
                        }

                        match method {
                            "item/agentMessage/delta" => {
                                if let Some(delta) = val.pointer("/params/delta").and_then(Value::as_str) {
                                    aggregated.push_str(delta);
                                    let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                        text: delta.to_string(),
                                    }).await;
                                }
                            }
                            "item/started" => {
                                if let Some(item) = val.pointer("/params/item") {
                                    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                                    if item_type != "userMessage" && item_type != "agentMessage" {
                                        let _ = tx.send(NormalizedAgentEvent::ToolActivity {
                                            tool_name: item_type.to_string(),
                                            summary: format!("Started {item_type}"),
                                            status: ToolStatus::Started,
                                        }).await;
                                    }
                                }
                            }
                            "item/completed" => {
                                if let Some(item) = val.pointer("/params/item") {
                                    let item_type = item.get("type").and_then(Value::as_str).unwrap_or("");
                                    if item_type == "agentMessage" {
                                        if aggregated.is_empty() {
                                            if let Some(text) = item.get("text").and_then(Value::as_str) {
                                                aggregated.push_str(text);
                                                let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                                    text: text.to_string(),
                                                }).await;
                                            }
                                        }
                                    } else if item_type != "userMessage" {
                                        let _ = tx.send(NormalizedAgentEvent::ToolActivity {
                                            tool_name: item_type.to_string(),
                                            summary: format!("Completed {item_type}"),
                                            status: ToolStatus::Completed,
                                        }).await;
                                    }
                                }
                            }
                            "thread/tokenUsage/updated" => {
                                let last = val.pointer("/params/tokenUsage/last");
                                let input_tokens = last.and_then(|v| v.get("inputTokens")).and_then(Value::as_i64).unwrap_or(0);
                                let output_tokens = last.and_then(|v| v.get("outputTokens")).and_then(Value::as_i64).unwrap_or(0);
                                let total_tokens = last
                                    .and_then(|v| v.get("totalTokens"))
                                    .and_then(Value::as_i64)
                                    .unwrap_or(input_tokens + output_tokens);
                                let context_window = val
                                    .pointer("/params/tokenUsage/modelContextWindow")
                                    .and_then(Value::as_i64);
                                let usage = TurnUsage {
                                    input_tokens,
                                    output_tokens,
                                    total_tokens,
                                    context_window,
                                    quota_used_percent: latest_quota,
                                };
                                turn_usage = Some(usage);
                            }
                            "account/rateLimits/updated" => {
                                if let Some(pct) = val.pointer("/params/rateLimits/primary/usedPercent").and_then(Value::as_f64) {
                                    latest_quota = Some(pct);
                                    if let Some(ref mut u) = turn_usage {
                                        u.quota_used_percent = Some(pct);
                                    } else {
                                        let u = TurnUsage {
                                            quota_used_percent: Some(pct),
                                            ..Default::default()
                                        };
                                        turn_usage = Some(u);
                                    }
                                }
                            }
                            "turn/completed" => {
                                if let Some(err) = val.pointer("/params/turn/error").filter(|v| !v.is_null()) {
                                    completed_error = Some(err.to_string());
                                }
                                break;
                            }
                            _ => {}
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        kill_child_process_group(&mut child).await;
                        return Err(AdapterError::ExecutionFailed(format!("App server stream error: {e}")));
                    }
                }
            }
        }
    }

    drop(stdin);
    kill_child_process_group(&mut child).await;

    if let Some(err_msg) = completed_error {
        return Err(AdapterError::ExecutionFailed(err_msg));
    }

    let (clean_text, delegations) = extract_delegations(&aggregated);
    Ok(AgentTurnOutcome {
        final_text: clean_text,
        native_session_id: Some(thread_id),
        transport_used: "app-server".to_string(),
        delegations,
        usage: turn_usage,
    })
}

async fn execute_via_codex_exec(
    req: &AgentTurnRequest,
    cancel_token: CancellationToken,
    tx: mpsc::Sender<NormalizedAgentEvent>,
) -> Result<AgentTurnOutcome, AdapterError> {
    let mut cmd = Command::new(&req.executable_path);
    configure_process_group(&mut cmd);

    let sandbox_mode = match req.permission_scope {
        ExecutionScope::ReadOnly => "read-only",
        ExecutionScope::WorkspaceWrite => "workspace-write",
    };

    cmd.arg("exec")
        .arg("--json")
        .arg("-s")
        .arg(sandbox_mode)
        .arg("--skip-git-repo-check")
        .arg("-c")
        .arg("approval_policy=\"never\"");

    if let Some(ref root) = req.workspace_root {
        if root.is_dir() {
            cmd.arg("-C").arg(root);
        }
    }
    if let Some(ref model) = req.model_override {
        if !model.trim().is_empty() {
            cmd.arg("-m").arg(model.trim());
        }
    }

    if let Some(ref sid) = req.native_session_id {
        cmd.arg("resume").arg(sid).arg(&req.prompt);
    } else {
        cmd.arg(&req.prompt);
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| AdapterError::ExecutionFailed(format!("Failed to spawn codex exec: {e}")))?;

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
                        match val.get("type").and_then(Value::as_str).unwrap_or("") {
                            "thread.started" => {
                                if let Some(tid) = val.get("thread_id").and_then(Value::as_str) {
                                    session_id = Some(tid.to_string());
                                    let _ = tx.send(NormalizedAgentEvent::SessionBound {
                                        native_session_id: tid.to_string(),
                                    }).await;
                                }
                            }
                            "item.completed" => {
                                if let Some(item) = val.get("item") {
                                    if item.get("type").and_then(Value::as_str) == Some("agent_message") {
                                        if let Some(text) = item.get("text").and_then(Value::as_str) {
                                            if !aggregated.is_empty() {
                                                aggregated.push('\n');
                                            }
                                            aggregated.push_str(text);
                                            let _ = tx.send(NormalizedAgentEvent::TextDelta {
                                                text: text.to_string(),
                                            }).await;
                                        }
                                    }
                                }
                            }
                            "turn.completed" => {
                                if let Some(u) = val.get("usage") {
                                    let input_tokens = u.get("input_tokens").and_then(Value::as_i64).unwrap_or(0);
                                    let output_tokens = u.get("output_tokens").and_then(Value::as_i64).unwrap_or(0);
                                    let usage = TurnUsage {
                                        input_tokens,
                                        output_tokens,
                                        total_tokens: input_tokens + output_tokens,
                                        context_window: None,
                                        quota_used_percent: None,
                                    };
                                    turn_usage = Some(usage);
                                }
                            }
                            "error" => {
                                if let Some(msg) = val.get("message").and_then(Value::as_str) {
                                    error_msg = Some(msg.to_string());
                                }
                            }
                            "turn.failed" => {
                                if let Some(msg) = val.pointer("/error/message").and_then(Value::as_str) {
                                    error_msg = Some(msg.to_string());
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
        return Err(AdapterError::ExecutionFailed(err));
    }

    if !status.success() && aggregated.is_empty() {
        let detail = if stderr_text.is_empty() {
            format!("codex exec exited with status {status}")
        } else {
            stderr_text
        };
        return Err(AdapterError::ExecutionFailed(detail));
    }

    let (clean_text, delegations) = extract_delegations(&aggregated);
    Ok(AgentTurnOutcome {
        final_text: clean_text,
        native_session_id: session_id,
        transport_used: "exec-json".to_string(),
        delegations,
        usage: turn_usage,
    })
}

struct ParsedCodexApproval {
    kind: String,
    command: Option<String>,
    cwd: Option<String>,
    reason: Option<String>,
    network_host: Option<String>,
}

fn parse_server_approval_request(method: &str, params: &Value) -> Option<ParsedCodexApproval> {
    let reason = params
        .get("reason")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let cwd = params
        .get("cwd")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    match method {
        "item/commandExecution/requestApproval" | "execCommandApproval" => {
            let cmd = params.get("command").and_then(|v| {
                if let Some(s) = v.as_str() {
                    Some(s.to_string())
                } else if let Some(arr) = v.as_array() {
                    let parts: Vec<&str> = arr.iter().filter_map(Value::as_str).collect();
                    if parts.is_empty() {
                        None
                    } else {
                        Some(parts.join(" "))
                    }
                } else {
                    None
                }
            });
            let host = params
                .pointer("/networkApprovalContext/host")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            Some(ParsedCodexApproval {
                kind: "command".to_string(),
                command: cmd,
                cwd,
                reason,
                network_host: host,
            })
        }
        "item/fileChange/requestApproval" | "applyPatchApproval" => {
            let grant_root = params
                .get("grantRoot")
                .and_then(Value::as_str)
                .map(|r| format!("Write access under {r}"));
            Some(ParsedCodexApproval {
                kind: "file_change".to_string(),
                command: grant_root,
                cwd,
                reason,
                network_host: None,
            })
        }
        "item/permissions/requestApproval" => {
            let net_requested = params
                .pointer("/permissions/network/enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut summary_parts = Vec::new();
            if net_requested {
                summary_parts.push("Network access".to_string());
            }
            if params
                .pointer("/permissions/fileSystem")
                .is_some_and(|v| !v.is_null())
            {
                summary_parts.push("Additional filesystem access".to_string());
            }
            let cmd = if summary_parts.is_empty() {
                Some("Additional sandbox permissions".to_string())
            } else {
                Some(summary_parts.join(" + "))
            };
            Some(ParsedCodexApproval {
                kind: "permissions".to_string(),
                command: cmd,
                cwd,
                reason,
                network_host: None,
            })
        }
        _ => None,
    }
}

fn build_approval_rpc_result(
    method: &str,
    orig_params: &Value,
    decision: CommandApprovalDecision,
) -> Value {
    match method {
        "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
            let dec = match decision {
                CommandApprovalDecision::Accept => "accept",
                CommandApprovalDecision::AcceptForSession => "acceptForSession",
                CommandApprovalDecision::Decline => "decline",
            };
            json!({ "decision": dec })
        }
        "item/permissions/requestApproval" => match decision {
            CommandApprovalDecision::Accept => json!({
                "permissions": orig_params.get("permissions").cloned().unwrap_or_else(|| json!({})),
                "scope": "turn"
            }),
            CommandApprovalDecision::AcceptForSession => json!({
                "permissions": orig_params.get("permissions").cloned().unwrap_or_else(|| json!({})),
                "scope": "session"
            }),
            CommandApprovalDecision::Decline => json!({
                "permissions": {},
                "scope": "turn"
            }),
        },
        "execCommandApproval" | "applyPatchApproval" => match decision {
            CommandApprovalDecision::Accept => json!({ "decision": "approved" }),
            CommandApprovalDecision::AcceptForSession => {
                json!({ "decision": "approved_for_session" })
            }
            CommandApprovalDecision::Decline => json!({
                "decision": {
                    "denied": {
                        "rejection": "Rejected by user in Synapse"
                    }
                }
            }),
        },
        _ => json!({}),
    }
}

async fn send_rpc(stdin: &mut tokio::process::ChildStdin, payload: &Value) -> Result<(), AdapterError> {
    let mut line = serde_json::to_string(payload)
        .map_err(|e| AdapterError::ExecutionFailed(e.to_string()))?;
    line.push('\n');
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|e| AdapterError::ExecutionFailed(format!("RPC write error: {e}")))?;
    stdin
        .flush()
        .await
        .map_err(|e| AdapterError::ExecutionFailed(format!("RPC flush error: {e}")))?;
    Ok(())
}

async fn wait_for_rpc_id(
    reader: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    expected_id: i64,
    cancel_token: &CancellationToken,
    child: &mut tokio::process::Child,
) -> Result<Value, AdapterError> {
    loop {
        tokio::select! {
            _ = cancel_token.cancelled() => {
                kill_child_process_group(child).await;
                return Err(AdapterError::Cancelled);
            }
            line_res = reader.next_line() => {
                match line_res {
                    Ok(Some(line)) => {
                        if let Ok(val) = serde_json::from_str::<Value>(line.trim()) {
                            if val.get("id").and_then(Value::as_i64) == Some(expected_id) {
                                return Ok(val);
                            }
                        }
                    }
                    Ok(None) => {
                        return Err(AdapterError::ExecutionFailed("app-server closed stdout unexpectedly".into()));
                    }
                    Err(e) => {
                        return Err(AdapterError::ExecutionFailed(format!("app-server read error: {e}")));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_v2_command_and_permissions_approval_requests() {
        let cmd_params = json!({
            "itemId": "item_1",
            "threadId": "th_1",
            "turnId": "turn_1",
            "startedAtMs": 1000,
            "command": "git push -u origin Release/V5.0.0",
            "cwd": "/tmp/flutter-app",
            "reason": "Need outbound network to push branch",
            "networkApprovalContext": { "host": "git.plzdev.ir" }
        });
        let parsed = parse_server_approval_request("item/commandExecution/requestApproval", &cmd_params)
            .expect("should parse command approval");
        assert_eq!(parsed.kind, "command");
        assert_eq!(parsed.command.as_deref(), Some("git push -u origin Release/V5.0.0"));
        assert_eq!(parsed.network_host.as_deref(), Some("git.plzdev.ir"));

        let accept_res = build_approval_rpc_result(
            "item/commandExecution/requestApproval",
            &cmd_params,
            CommandApprovalDecision::Accept,
        );
        assert_eq!(accept_res, json!({ "decision": "accept" }));

        let perm_params = json!({
            "cwd": "/tmp/flutter-app",
            "permissions": { "network": { "enabled": true } },
            "reason": "Git push"
        });
        let perm_parsed = parse_server_approval_request("item/permissions/requestApproval", &perm_params)
            .expect("should parse permissions approval");
        assert_eq!(perm_parsed.kind, "permissions");
        let perm_res = build_approval_rpc_result(
            "item/permissions/requestApproval",
            &perm_params,
            CommandApprovalDecision::AcceptForSession,
        );
        assert_eq!(perm_res["scope"], "session");
        assert_eq!(perm_res["permissions"]["network"]["enabled"], true);
    }
}
