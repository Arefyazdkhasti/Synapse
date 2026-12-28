use super::{
    configure_process_group, kill_child_process_group, resolve_executable, run_quick_command,
};
use crate::domain::{AgentModelOption, AgentProvider};
use serde_json::{json, Value};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// Discovers live available models from the provider's CLI when supported,
/// merging/falling back to curated catalogs with capability summaries.
pub async fn list_models_for_provider(
    provider: AgentProvider,
    custom_path: Option<&str>,
) -> Vec<AgentModelOption> {
    match provider {
        AgentProvider::Codex => {
            if let Some(models) = probe_codex_models(custom_path).await {
                if !models.is_empty() {
                    return models;
                }
            }
            curated_fallback_models(provider)
        }
        AgentProvider::Cursor => {
            if let Some(models) = probe_cursor_models(custom_path).await {
                if !models.is_empty() {
                    return models;
                }
            }
            curated_fallback_models(provider)
        }
        AgentProvider::Grok => {
            if let Some(models) = probe_grok_models(custom_path).await {
                if !models.is_empty() {
                    return models;
                }
            }
            curated_fallback_models(provider)
        }
        AgentProvider::Opencode => {
            if let Some(models) = probe_opencode_models(custom_path).await {
                if !models.is_empty() {
                    return models;
                }
            }
            curated_fallback_models(provider)
        }
        AgentProvider::Gemini => {
            if let Ok((exe, true)) = super::gemini::resolve_gemini_binary(custom_path) {
                if let Some(models) = probe_agy_models(&exe).await {
                    if !models.is_empty() {
                        return models;
                    }
                }
                return curated_agy_fallback_models();
            }
            curated_fallback_models(AgentProvider::Gemini)
        }
        AgentProvider::Claude => curated_fallback_models(provider),
    }
}

async fn probe_agy_models(exe: &std::path::Path) -> Option<Vec<AgentModelOption>> {
    let mut cmd = Command::new(exe);
    cmd.arg("models");
    configure_process_group(&mut cmd);
    let output = tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed = parse_agy_models_output(&stdout);
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

pub fn parse_agy_models_output(raw: &str) -> Vec<AgentModelOption> {
    let mut out = Vec::new();
    for segment in raw.split(['\r', '\n']) {
        let cleaned = strip_ansi_and_zwsp(segment);
        let trimmed = cleaned.trim();
        if trimmed.is_empty()
            || trimmed.contains("Fetching available models")
            || trimmed.starts_with("Available")
        {
            continue;
        }
        let Some((id_part, label_part)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        let id = id_part.trim();
        let display_name = label_part.trim();
        if id.is_empty()
            || display_name.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            continue;
        }
        if !out.iter().any(|m: &AgentModelOption| m.id == id) {
            let is_default = id == "gemini-helium-medium" || out.is_empty();
            out.push(AgentModelOption {
                id: id.to_string(),
                display_name: display_name.to_string(),
                best_for: infer_capability_summary(AgentProvider::Gemini, id, Some(display_name)),
                is_default,
            });
        }
    }
    if out.iter().filter(|m| m.is_default).count() > 1 {
        let has_medium = out.iter().any(|m| m.id == "gemini-helium-medium");
        for m in &mut out {
            m.is_default = if has_medium {
                m.id == "gemini-helium-medium"
            } else {
                false
            };
        }
        if !has_medium {
            if let Some(first) = out.first_mut() {
                first.is_default = true;
            }
        }
    }
    out
}

fn curated_agy_fallback_models() -> Vec<AgentModelOption> {
    vec![
        AgentModelOption {
            id: "gemini-helium-medium".to_string(),
            display_name: "Gemini Helium (Medium)".to_string(),
            best_for: infer_capability_summary(AgentProvider::Gemini, "gemini-helium-medium", None),
            is_default: true,
        },
        AgentModelOption {
            id: "gemini-helium-high".to_string(),
            display_name: "Gemini Helium (High)".to_string(),
            best_for: infer_capability_summary(AgentProvider::Gemini, "gemini-helium-high", None),
            is_default: false,
        },
        AgentModelOption {
            id: "gemini-helium-xhigh".to_string(),
            display_name: "Gemini Helium (XHigh)".to_string(),
            best_for: infer_capability_summary(AgentProvider::Gemini, "gemini-helium-xhigh", None),
            is_default: false,
        },
        AgentModelOption {
            id: "gemini-helium-low".to_string(),
            display_name: "Gemini Helium (Low)".to_string(),
            best_for: infer_capability_summary(AgentProvider::Gemini, "gemini-helium-low", None),
            is_default: false,
        },
        AgentModelOption {
            id: "gemini-4-hydrogen-high".to_string(),
            display_name: "Gemini Hydrogen (High)".to_string(),
            best_for: infer_capability_summary(
                AgentProvider::Gemini,
                "gemini-4-hydrogen-high",
                None,
            ),
            is_default: false,
        },
        AgentModelOption {
            id: "gemini-4-hydrogen-xhigh".to_string(),
            display_name: "Gemini Hydrogen (XHigh)".to_string(),
            best_for: infer_capability_summary(
                AgentProvider::Gemini,
                "gemini-4-hydrogen-xhigh",
                None,
            ),
            is_default: false,
        },
    ]
}

async fn probe_codex_models(custom_path: Option<&str>) -> Option<Vec<AgentModelOption>> {
    let exe = resolve_executable("codex", custom_path).ok()?;
    let mut cmd = Command::new(&exe);
    cmd.args(["app-server", "--listen", "stdio://"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    configure_process_group(&mut cmd);

    let mut child = cmd.spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;

    let probe_fut = async {
        let init = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "clientInfo": { "name": "synapse", "version": "0.1.0" }
            }
        });
        stdin
            .write_all(format!("{}\n", init).as_bytes())
            .await
            .ok()?;

        let initialized = json!({
            "jsonrpc": "2.0",
            "method": "initialized",
            "params": {}
        });
        stdin
            .write_all(format!("{}\n", initialized).as_bytes())
            .await
            .ok()?;

        let list_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "model/list",
            "params": {}
        });
        stdin
            .write_all(format!("{}\n", list_req).as_bytes())
            .await
            .ok()?;
        let _ = stdin.flush().await;

        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                if val.get("id").and_then(|v| v.as_i64()) == Some(2) {
                    return parse_codex_model_list_response(&val);
                }
            }
        }
        None
    };

    let result = tokio::time::timeout(std::time::Duration::from_secs(5), probe_fut)
        .await
        .ok()
        .flatten();
    kill_child_process_group(&mut child).await;
    result
}

pub fn parse_codex_model_list_response(val: &Value) -> Option<Vec<AgentModelOption>> {
    let data = val.pointer("/result/data")?.as_array()?;
    let mut out = Vec::new();
    for item in data {
        if item.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(id) = item
            .get("model")
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let display_name = item
            .get("displayName")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(id)
            .to_string();
        let cli_desc = item
            .get("description")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let is_default = item
            .get("isDefault")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        out.push(AgentModelOption {
            id: id.to_string(),
            display_name,
            best_for: infer_capability_summary(AgentProvider::Codex, id, cli_desc),
            is_default,
        });
    }
    Some(out)
}

async fn probe_cursor_models(custom_path: Option<&str>) -> Option<Vec<AgentModelOption>> {
    let exe = resolve_executable("cursor-agent", custom_path).ok()?;
    let (ok, stdout, _) = run_quick_command(&exe, &["models"]).await.ok()?;
    if !ok || stdout.trim().is_empty() {
        return None;
    }
    let parsed = parse_cursor_models_output(&stdout);
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

pub fn parse_cursor_models_output(raw: &str) -> Vec<AgentModelOption> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let cleaned = strip_ansi_and_zwsp(line);
        let trimmed = cleaned.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("Available models")
            || trimmed.starts_with("Tip:")
        {
            continue;
        }
        let Some((left, right)) = trimmed.split_once(" - ") else {
            continue;
        };
        let id = left.trim();
        let label = right.trim();
        if id.is_empty() || id.contains(' ') {
            continue;
        }
        let lower_label = label.to_lowercase();
        let is_default = lower_label.contains("default");
        out.push(AgentModelOption {
            id: id.to_string(),
            display_name: label.to_string(),
            best_for: infer_capability_summary(AgentProvider::Cursor, id, Some(label)),
            is_default,
        });
    }
    out
}

async fn probe_grok_models(custom_path: Option<&str>) -> Option<Vec<AgentModelOption>> {
    let exe = resolve_executable("grok", custom_path).ok()?;
    let (ok, stdout, _) = run_quick_command(&exe, &["models"]).await.ok()?;
    if !ok || stdout.trim().is_empty() {
        return None;
    }
    let parsed = parse_grok_models_output(&stdout);
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

pub fn parse_grok_models_output(raw: &str) -> Vec<AgentModelOption> {
    let mut out = Vec::new();
    let mut default_id: Option<String> = None;

    for line in raw.lines() {
        let cleaned = strip_ansi_and_zwsp(line);
        let trimmed = cleaned.trim();
        if let Some(rest) = trimmed.strip_prefix("Default model:") {
            let def = rest.trim();
            if !def.is_empty() {
                default_id = Some(def.to_string());
            }
            continue;
        }
        if let Some(bullet) = trimmed
            .strip_prefix('*')
            .or_else(|| trimmed.strip_prefix('-'))
        {
            let entry = bullet.trim();
            let is_default_marked = entry.to_lowercase().contains("(default)");
            let id = entry
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() {
                continue;
            }
            let is_default =
                is_default_marked || default_id.as_deref() == Some(id.as_str());
            if !out.iter().any(|m: &AgentModelOption| m.id == id) {
                out.push(AgentModelOption {
                    display_name: id.clone(),
                    best_for: infer_capability_summary(AgentProvider::Grok, &id, None),
                    is_default,
                    id,
                });
            }
        }
    }

    if out.is_empty() {
        if let Some(def) = default_id {
            out.push(AgentModelOption {
                display_name: def.clone(),
                best_for: infer_capability_summary(AgentProvider::Grok, &def, None),
                is_default: true,
                id: def,
            });
        }
    }
    out
}

async fn probe_opencode_models(custom_path: Option<&str>) -> Option<Vec<AgentModelOption>> {
    let exe = resolve_executable("opencode", custom_path).ok()?;
    let (ok, stdout, _) = run_quick_command(&exe, &["models"]).await.ok()?;
    if !ok || stdout.trim().is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for (idx, line) in stdout.lines().enumerate() {
        let cleaned = strip_ansi_and_zwsp(line);
        let id = cleaned.trim();
        if id.is_empty() || id.contains(' ') || !id.contains('/') {
            continue;
        }
        let display_name = id.split('/').last().unwrap_or(id).to_string();
        out.push(AgentModelOption {
            id: id.to_string(),
            display_name,
            best_for: infer_capability_summary(AgentProvider::Opencode, id, None),
            is_default: idx == 0,
        });
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

pub fn curated_fallback_models(provider: AgentProvider) -> Vec<AgentModelOption> {
    match provider {
        AgentProvider::Gemini => vec![
            AgentModelOption {
                id: "gemini-2.5-flash".to_string(),
                display_name: "Gemini 2.5 Flash".to_string(),
                best_for: "Recommended for free API keys and daily tasks; fast, reliable, and strong at coding and analysis".to_string(),
                is_default: true,
            },
            AgentModelOption {
                id: "gemini-3.5-flash-lite".to_string(),
                display_name: "Gemini 3.5 Flash-Lite".to_string(),
                best_for: "Ultra-fast and lightweight; ideal for free-tier keys, quick questions, and minor edits".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "gemini-3-flash-preview".to_string(),
                display_name: "Gemini 3 Flash (Preview)".to_string(),
                best_for: "Next-gen high-speed model for interactive coding (tighter free-tier quota)".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "gemini-3.1-pro-preview".to_string(),
                display_name: "Gemini 3.1 Pro (Preview)".to_string(),
                best_for: "Deep reasoning for complex architecture and tricky bugs (requires paid AI Studio plan)".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "auto".to_string(),
                display_name: "Auto (CLI Default)".to_string(),
                best_for: "Automatic CLI routing (routes to gemini-2.5-flash automatically on free API keys)".to_string(),
                is_default: false,
            },
        ],
        AgentProvider::Codex => vec![
            AgentModelOption {
                id: "gpt-6-luna".to_string(),
                display_name: "GPT-6-Luna".to_string(),
                best_for: infer_capability_summary(AgentProvider::Codex, "gpt-6-luna", None),
                is_default: true,
            },
            AgentModelOption {
                id: "gpt-5.6-luna".to_string(),
                display_name: "GPT-5.6-Luna".to_string(),
                best_for: infer_capability_summary(AgentProvider::Codex, "gpt-5.6-luna", None),
                is_default: false,
            },
        ],
        AgentProvider::Claude => vec![
            AgentModelOption {
                id: "default".to_string(),
                display_name: "Default (CLI Routing)".to_string(),
                best_for: "Claude Code default routing based on your plan and request type".to_string(),
                is_default: true,
            },
            AgentModelOption {
                id: "sonnet".to_string(),
                display_name: "Claude Sonnet (Latest)".to_string(),
                best_for: "Balanced speed and intelligence; best daily driver for coding and refactoring".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "opus".to_string(),
                display_name: "Claude Opus (Latest)".to_string(),
                best_for: "Deepest analysis, architecture design, and complex debugging (higher usage)".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "haiku".to_string(),
                display_name: "Claude Haiku (Latest)".to_string(),
                best_for: "Ultra-fast and low-cost for simple edits, summaries, and quick lookups".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "claude-sonnet-4-5".to_string(),
                display_name: "Claude Sonnet 4.5".to_string(),
                best_for: "Accurate coding, test generation, and fast code reviews".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "claude-opus-4-1".to_string(),
                display_name: "Claude Opus 4.1".to_string(),
                best_for: "High-level reasoning for architectural decisions and multi-layer bugs".to_string(),
                is_default: false,
            },
        ],
        AgentProvider::Opencode => vec![
            AgentModelOption {
                id: "anthropic/claude-sonnet-4-5".to_string(),
                display_name: "Claude Sonnet 4.5".to_string(),
                best_for: "Fast and balanced for agentic coding and multi-file edits".to_string(),
                is_default: true,
            },
            AgentModelOption {
                id: "openai/gpt-5".to_string(),
                display_name: "GPT-5".to_string(),
                best_for: "Strong engineering reasoning for system design and deep debugging".to_string(),
                is_default: false,
            },
            AgentModelOption {
                id: "google/gemini-2.5-pro".to_string(),
                display_name: "Gemini 2.5 Pro".to_string(),
                best_for: "Large-codebase analysis with an expansive context window".to_string(),
                is_default: false,
            },
        ],
        AgentProvider::Grok => vec![AgentModelOption {
            id: "grok-4.5".to_string(),
            display_name: "grok-4.5".to_string(),
            best_for: infer_capability_summary(AgentProvider::Grok, "grok-4.5", None),
            is_default: true,
        }],
        AgentProvider::Cursor => vec![
            AgentModelOption {
                id: "auto".to_string(),
                display_name: "Auto".to_string(),
                best_for: infer_capability_summary(AgentProvider::Cursor, "auto", None),
                is_default: true,
            },
            AgentModelOption {
                id: "composer-2.5".to_string(),
                display_name: "Composer 2.5".to_string(),
                best_for: infer_capability_summary(AgentProvider::Cursor, "composer-2.5", None),
                is_default: false,
            },
            AgentModelOption {
                id: "gpt-5.3-codex".to_string(),
                display_name: "Codex 5.3".to_string(),
                best_for: infer_capability_summary(AgentProvider::Cursor, "gpt-5.3-codex", None),
                is_default: false,
            },
            AgentModelOption {
                id: "claude-sonnet-5-thinking-high".to_string(),
                display_name: "Claude Sonnet 5 1M Thinking".to_string(),
                best_for: infer_capability_summary(
                    AgentProvider::Cursor,
                    "claude-sonnet-5-thinking-high",
                    None,
                ),
                is_default: false,
            },
            AgentModelOption {
                id: "claude-opus-5-thinking-high".to_string(),
                display_name: "Claude Opus 5 1M Thinking".to_string(),
                best_for: infer_capability_summary(
                    AgentProvider::Cursor,
                    "claude-opus-5-thinking-high",
                    None,
                ),
                is_default: false,
            },
        ],
    }
}

pub fn infer_capability_summary(
    _provider: AgentProvider,
    id: &str,
    cli_desc: Option<&str>,
) -> String {
    let lower = id.to_lowercase();
    match lower.as_str() {
        "auto" => return "Automatically selects the best model for task complexity and cost".to_string(),
        "default" => return "Default model recommended by the CLI based on your account configuration".to_string(),
        "gpt-6-luna" => {
            return "Fast, cost-effective Codex model for everyday coding, tests, and quick fixes".to_string();
        }
        "gpt-5.6-luna" => {
            return "Balanced code reasoning for standard development workflows".to_string();
        }
        "grok-4.5" => {
            return "Primary Grok Build model; fast at live debugging, code analysis, and file edits".to_string();
        }
        _ => {}
    }

    if lower.contains("composer") && lower.contains("fast") {
        return "Cursor's ultra-fast proprietary model for instant code completion and edits".to_string();
    }
    if lower.contains("composer") {
        return "Cursor's proprietary model tuned for interactive multi-file edits".to_string();
    }
    if lower.contains("opus") && lower.contains("thinking") {
        return "Maximum reasoning depth and step-by-step thinking for hard architecture and bugs".to_string();
    }
    if lower.contains("opus") {
        return "Anthropic's most capable model for system architecture and deep analysis".to_string();
    }
    if lower.contains("sonnet") && lower.contains("thinking") {
        return "Structured step-by-step reasoning with strong balance of speed, code quality, and cost".to_string();
    }
    if lower.contains("sonnet") {
        return "Versatile, well-balanced model for everyday development, reviews, and refactoring".to_string();
    }
    if lower.contains("haiku") {
        return "Very fast and lightweight for quick tasks and instant replies".to_string();
    }
    if lower.contains("codex") && lower.contains("xhigh") {
        return "Deepest Codex reasoning for highly complex engineering problems".to_string();
    }
    if lower.contains("codex") && lower.contains("high") {
        return "High-capacity Codex model for large refactors, architecture, and tough bugs".to_string();
    }
    if lower.contains("codex") && lower.contains("low") {
        return "Fast, economical Codex variant for lightweight everyday edits".to_string();
    }
    if lower.contains("codex") {
        return "Specialized in agentic coding, tool execution, and thorough technical review".to_string();
    }
    if lower.contains("helium") || lower.contains("hydrogen") {
        let family = if lower.contains("hydrogen") {
            "Gemini Hydrogen"
        } else {
            "Gemini Helium"
        };
        if lower.contains("xhigh") {
            return format!("{family} (XHigh): Maximum reasoning depth and multi-layer analysis for heavy engineering tasks");
        }
        if lower.contains("high") {
            return format!("{family} (High): Strong reasoning for architecture reviews, refactoring, and complex debugging");
        }
        if lower.contains("medium") {
            return format!("{family} (Medium): Great balance of speed and precision for daily coding");
        }
        if lower.contains("low") {
            return format!("{family} (Low): Ultra-fast and efficient for quick queries and light edits");
        }
    }
    if lower.contains("flash") {
        return "High speed and low latency for rapid coding and everyday tasks".to_string();
    }
    if lower.contains("gemini") && lower.contains("pro") {
        return "Deep reasoning with a wide context window for full-codebase analysis".to_string();
    }
    if lower.contains("grok") && lower.contains("low") {
        return "Ultra-fast Grok responses for small fixes and instant checks".to_string();
    }
    if lower.contains("grok") && lower.contains("high") {
        return "Deeper analysis and stronger reasoning for complex bugs".to_string();
    }
    if lower.contains("grok") {
        return "Fast and direct at troubleshooting, implementation, and code review".to_string();
    }
    if lower.contains("high") {
        return "High-reasoning preset for complex, multi-file engineering tasks".to_string();
    }
    if lower.contains("low") {
        return "Fast, lightweight preset for short everyday tasks".to_string();
    }
    if let Some(desc) = cli_desc {
        if !desc.trim().is_empty() && desc.trim().to_lowercase() != lower {
            return format!("CLI note: {}", desc.trim());
        }
    }
    "General-purpose coding model suited for debugging and project edits".to_string()
}

fn strip_ansi_and_zwsp(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                chars.next();
                while let Some(&nc) = chars.peek() {
                    chars.next();
                    if nc.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\u{200b}' || c == '\u{feff}' {
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cursor_models_and_strips_zwsp() {
        let sample = "\x1b[2K\u{200b}Available models\n\nauto - Auto (current, default)\ncomposer-2.5 - Composer 2.5\nclaude-opus-5-thinking-high - Claude Opus 5 1M Thinking\u{200b}\n";
        let models = parse_cursor_models_output(sample);
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "auto");
        assert!(models[0].is_default);
        assert_eq!(models[1].id, "composer-2.5");
        assert!(!models[1].best_for.is_empty());
        assert_eq!(models[2].id, "claude-opus-5-thinking-high");
        assert!(models[2].best_for.contains("reasoning"));
    }

    #[test]
    fn parses_grok_models_output() {
        let sample = "Default model: grok-4.5\n\nAvailable models:\n  * grok-4.5 (default)\n";
        let models = parse_grok_models_output(sample);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "grok-4.5");
        assert!(models[0].is_default);
        assert!(!models[0].best_for.is_empty());
    }

    #[test]
    fn parses_codex_model_list_and_skips_hidden() {
        let payload = json!({
            "id": 2,
            "result": {
                "data": [
                    {
                        "id": "gpt-6-luna",
                        "model": "gpt-6-luna",
                        "displayName": "GPT-6-Luna",
                        "description": "Fast and affordable model for easier tasks.",
                        "hidden": false,
                        "isDefault": true
                    },
                    {
                        "id": "gpt-reserve",
                        "model": "gpt-reserve",
                        "displayName": "GPT-Reserve",
                        "hidden": true,
                        "isDefault": false
                    }
                ]
            }
        });
        let models = parse_codex_model_list_response(&payload).unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gpt-6-luna");
        assert!(models[0].is_default);
    }

    #[test]
    fn parses_agy_models_output() {
        let sample = "\r⠋ Fetching available models...\r⠙ Fetching available models...\rgemini-helium-high        Gemini Helium (High)\ngemini-helium-medium      Gemini Helium (Medium)\ngemini-4-hydrogen-xhigh   Gemini Hydrogen (XHigh)\n";
        let models = parse_agy_models_output(sample);
        assert_eq!(models.len(), 3);
        assert_eq!(models[0].id, "gemini-helium-high");
        assert!(!models[0].is_default);
        assert_eq!(models[1].id, "gemini-helium-medium");
        assert!(models[1].is_default);
        assert_eq!(models[2].id, "gemini-4-hydrogen-xhigh");
        assert!(models[2].best_for.contains("XHigh"));
    }

    #[test]
    fn curated_fallbacks_exist_for_all_providers() {
        for provider in AgentProvider::all() {
            let list = curated_fallback_models(provider);
            assert!(!list.is_empty());
            assert!(list.iter().all(|m| !m.best_for.is_empty()));
        }
    }
}
