use crate::adapters::model_catalog::curated_fallback_models;
use crate::adapters::{get_adapter, AgentTurnRequest, NormalizedAgentEvent};
use crate::domain::{
    AgentInfo, AgentModelOption, AgentProvider, AgentStatus, ExecutionScope, RouteRecommendation,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    ArchitectureDeep,
    CodeDebugRefactor,
    LargeContextSummary,
    QuickTask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CostTier {
    Low = 1,
    Balanced = 2,
    High = 3,
}

impl CostTier {
    fn as_str(self) -> &'static str {
        match self {
            CostTier::Low => "Low",
            CostTier::Balanced => "Balanced",
            CostTier::High => "High",
        }
    }
}

#[derive(Debug, Clone)]
struct ScoredCandidate {
    agent: AgentInfo,
    model_id: String,
    display_name: String,
    cost_tier: CostTier,
    score: i32,
    reason: String,
}

#[derive(Debug, Deserialize)]
struct AiRouterJson {
    agent: String,
    model: Option<String>,
    reason: Option<String>,
}

/// Evaluates active agents and models for a prompt, optionally using a fast CLI judge
/// when local confidence is low and `allow_ai_fallback` is true.
pub async fn recommend_route(
    prompt: &str,
    agents: &[AgentInfo],
    model_cache: &HashMap<AgentProvider, Vec<AgentModelOption>>,
    current_agent: Option<AgentProvider>,
    selected_files: &[String],
    scope: ExecutionScope,
    allow_ai_fallback: bool,
) -> Result<RouteRecommendation, String> {
    let active_agents: Vec<AgentInfo> = agents
        .iter()
        .filter(|a| a.enabled && matches!(a.status, AgentStatus::Available | AgentStatus::Running))
        .cloned()
        .collect();

    if active_agents.is_empty() {
        return Err("No active and ready CLI agents found.".to_string());
    }

    let (task_kind, scored) =
        score_all_candidates(prompt, &active_agents, model_cache, selected_files, scope);

    let mut rec = build_recommendation(
        task_kind,
        &scored,
        &active_agents,
        current_agent,
    )?;

    if allow_ai_fallback && rec.confidence < 0.72 && prompt.trim().chars().count() >= 20 {
        if let Some(ai_choice) =
            try_ai_router_judge(prompt, &active_agents, &scored, selected_files, scope).await
        {
            if let Some(matched) = find_matching_candidate(&scored, ai_choice.agent, ai_choice.model.as_deref()) {
                let current_cand = find_current_candidate(&scored, &active_agents, current_agent);
                let current_score = current_cand.as_ref().map(|c| c.score).unwrap_or(0);
                let current_cost = current_cand
                    .as_ref()
                    .map(|c| c.cost_tier)
                    .unwrap_or(matched.cost_tier);
                let is_better = is_meaningfully_better(&matched, current_agent, current_cand.as_ref(), current_score, 0);

                rec = RouteRecommendation {
                    agent_id: matched.agent.id,
                    agent_name: matched.agent.display_name.clone(),
                    model_id: matched.model_id.clone(),
                    model_display_name: matched.display_name.clone(),
                    reason: ai_choice
                        .reason
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| matched.reason.clone()),
                    cost_comparison: compare_costs(matched.cost_tier, current_cost),
                    cost_tier: matched.cost_tier.as_str().to_string(),
                    source: "ai_router".to_string(),
                    confidence: 0.86,
                    is_better_than_current: is_better,
                    current_agent_id: current_agent,
                    current_model_id: current_cand.map(|c| c.model_id),
                };
            }
        }
    }

    Ok(rec)
}

/// Instant local capability & cost recommendation (<1ms, zero tokens).
#[cfg(test)]
pub fn recommend_route_local(
    prompt: &str,
    agents: &[AgentInfo],
    model_cache: &HashMap<AgentProvider, Vec<AgentModelOption>>,
    current_agent: Option<AgentProvider>,
    selected_files: &[String],
    scope: ExecutionScope,
) -> Result<RouteRecommendation, String> {
    let active_agents: Vec<AgentInfo> = agents
        .iter()
        .filter(|a| a.enabled && matches!(a.status, AgentStatus::Available | AgentStatus::Running))
        .cloned()
        .collect();

    if active_agents.is_empty() {
        return Err("No active and ready CLI agents found.".to_string());
    }

    let (task_kind, scored) =
        score_all_candidates(prompt, &active_agents, model_cache, selected_files, scope);
    build_recommendation(task_kind, &scored, &active_agents, current_agent)
}

pub fn classify_task(prompt: &str, selected_files: &[String], scope: ExecutionScope) -> (TaskKind, bool) {
    let lower = prompt.to_lowercase();
    let trimmed_len = prompt.trim().chars().count();

    let arch_hits = count_keyword_hits(
        &lower,
        &[
            "architect",
            "system design",
            "tradeoff",
            "trade-off",
            "scalab",
            "security",
            "vulnerab",
            "race condition",
            "deadlock",
            "concurren",
            "audit",
            "migration strategy",
            "معماری",
            "طراحی سیستم",
            "امنیت",
            "دیباگ عمیق",
            "اسکیل",
        ],
    );

    let code_hits = count_keyword_hits(
        &lower,
        &[
            "fix",
            "bug",
            "error",
            "exception",
            "stack trace",
            "refactor",
            "implement",
            "test",
            "compile",
            "build",
            "diff",
            "merge request",
            "pull request",
            "review",
            "debug",
            "typescript",
            "rust",
            "flutter",
            "dart",
            "python",
            "sql",
            "api",
            "function",
            "component",
            "باگ",
            "خطا",
            "ارور",
            "ریفکتور",
            "رفع",
            "تست",
            "کد",
            "دیباگ",
            "مرج",
            "پیاده‌سازی",
        ],
    ) + usize::from(lower.contains("```") || lower.contains(".rs") || lower.contains(".tsx") || lower.contains(".dart") || lower.contains(".py"));

    let summary_hits = count_keyword_hits(
        &lower,
        &[
            "summarize",
            "summary",
            "overview",
            "entire repo",
            "whole codebase",
            "all files",
            "documentation",
            "readme",
            "compare",
            "خلاصه",
            "کل پروژه",
            "مرور کلی",
            "مستند",
        ],
    );

    let quick_hits = count_keyword_hits(
        &lower,
        &[
            "what is",
            "briefly",
            "quick",
            "translate",
            "typo",
            "rename",
            "css",
            "color",
            "meaning",
            "چیه",
            "خلاصه‌اش",
            "ترجمه",
            "سریع",
            "کوتاه",
        ],
    );

    let file_count = selected_files.len();

    if summary_hits >= 2
        || (summary_hits >= 1 && arch_hits <= 1 && code_hits == 0)
        || (file_count >= 4 && arch_hits <= 1)
        || trimmed_len > 1400
    {
        let clear = summary_hits >= 1 || file_count >= 4;
        return (TaskKind::LargeContextSummary, clear);
    }
    if arch_hits >= 2 || (arch_hits >= 1 && (trimmed_len > 220 || file_count >= 2)) {
        return (TaskKind::ArchitectureDeep, arch_hits >= 2 || code_hits == 0);
    }
    if code_hits >= 2 || (code_hits >= 1 && (scope == ExecutionScope::WorkspaceWrite || file_count >= 1 || trimmed_len >= 65)) {
        return (TaskKind::CodeDebugRefactor, code_hits >= 2 || scope == ExecutionScope::WorkspaceWrite);
    }
    if quick_hits >= 1 || (trimmed_len < 95 && file_count == 0 && code_hits == 0 && arch_hits == 0) {
        return (TaskKind::QuickTask, quick_hits >= 1);
    }
    if code_hits >= 1 {
        return (TaskKind::CodeDebugRefactor, false);
    }
    (TaskKind::QuickTask, false)
}

fn count_keyword_hits(haystack: &str, keywords: &[&str]) -> usize {
    keywords.iter().filter(|kw| haystack.contains(**kw)).count()
}

fn score_all_candidates(
    prompt: &str,
    active_agents: &[AgentInfo],
    model_cache: &HashMap<AgentProvider, Vec<AgentModelOption>>,
    selected_files: &[String],
    scope: ExecutionScope,
) -> (TaskKind, Vec<ScoredCandidate>) {
    let (task_kind, _clear_signal) = classify_task(prompt, selected_files, scope);
    let mut candidates = Vec::new();

    for agent in active_agents {
        let mut options = model_cache
            .get(&agent.id)
            .filter(|m| !m.is_empty())
            .cloned()
            .unwrap_or_else(|| curated_fallback_models(agent.id));

        if let Some(ref configured) = agent.default_model {
            let trimmed = configured.trim();
            if !trimmed.is_empty() && !options.iter().any(|o| o.id == trimmed) {
                options.insert(
                    0,
                    AgentModelOption {
                        id: trimmed.to_string(),
                        display_name: trimmed.to_string(),
                        best_for: "User-configured default model".to_string(),
                        is_default: true,
                    },
                );
            }
        }

        for opt in options {
            // Skip meta-routing entries like "auto" / "default" when better concrete models exist,
            // except when it's the only option for that provider.
            if (opt.id.eq_ignore_ascii_case("auto") || opt.id.eq_ignore_ascii_case("default"))
                && active_agents.len() > 1
            {
                continue;
            }
            let scored = score_single_candidate(agent, &opt, task_kind, selected_files.len(), scope);
            candidates.push(scored);
        }
    }

    candidates.sort_by(|a, b| b.score.cmp(&a.score));
    (task_kind, candidates)
}

fn infer_cost_tier(provider: AgentProvider, model_id: &str) -> CostTier {
    let lower = model_id.to_lowercase();
    if lower.contains("flash-lite")
        || lower.contains("flash")
        || lower.contains("haiku")
        || lower.contains("low")
        || lower.contains("fast")
        || lower == "auto"
    {
        return CostTier::Low;
    }
    if lower.contains("opus")
        || lower.contains("xhigh")
        || lower.contains("thinking-high")
        || (lower.contains("codex") && lower.contains("high"))
        || lower.contains("3.1-pro")
        || lower.contains("2.5-pro")
        || lower == "openai/gpt-5"
    {
        return CostTier::High;
    }
    match provider {
        AgentProvider::Gemini if !lower.contains("pro") => CostTier::Low,
        _ => CostTier::Balanced,
    }
}

fn score_single_candidate(
    agent: &AgentInfo,
    opt: &AgentModelOption,
    task: TaskKind,
    file_count: usize,
    scope: ExecutionScope,
) -> ScoredCandidate {
    let lower = opt.id.to_lowercase();
    let cost_tier = infer_cost_tier(agent.id, &opt.id);

    let mut score: i32 = 50;

    match task {
        TaskKind::CodeDebugRefactor => {
            score += match agent.id {
                AgentProvider::Codex => 30,
                AgentProvider::Claude => 26,
                AgentProvider::Cursor => 24,
                AgentProvider::Opencode => 20,
                AgentProvider::Grok => 16,
                AgentProvider::Gemini => 12,
            };
            if lower.contains("gpt-6-luna") || lower.contains("gpt-5.6-luna") || lower.contains("codex") {
                score += 14;
            } else if lower.contains("sonnet") || lower.contains("composer") {
                score += 12;
            } else if lower.contains("opus") || lower.contains("xhigh") || lower.contains("high") {
                score += 10;
            } else if lower.contains("flash-lite") || lower.contains("haiku") {
                score -= 10;
            }
            if scope == ExecutionScope::WorkspaceWrite {
                score += match agent.id {
                    AgentProvider::Codex | AgentProvider::Claude | AgentProvider::Cursor => 6,
                    _ => 0,
                };
            }
            // Value efficiency: prefer Balanced over High unless explicitly heavy architecture
            if cost_tier == CostTier::Balanced {
                score += 5;
            }
        }
        TaskKind::ArchitectureDeep => {
            score += match agent.id {
                AgentProvider::Claude => 28,
                AgentProvider::Codex => 26,
                AgentProvider::Gemini => 22,
                AgentProvider::Opencode => 18,
                AgentProvider::Cursor => 16,
                AgentProvider::Grok => 14,
            };
            if lower.contains("opus") || lower.contains("xhigh") || lower.contains("thinking") || lower.contains("3.1-pro") || lower.contains("2.5-pro") {
                score += 16;
            } else if lower.contains("high") || lower.contains("sonnet") || lower.contains("gpt-6-luna") {
                score += 11;
            } else if lower.contains("flash-lite") || lower.contains("haiku") || lower.contains("low") {
                score -= 14;
            }
        }
        TaskKind::LargeContextSummary => {
            score += match agent.id {
                AgentProvider::Gemini => 30,
                AgentProvider::Claude => 22,
                AgentProvider::Opencode => 18,
                AgentProvider::Codex => 14,
                AgentProvider::Cursor => 14,
                AgentProvider::Grok => 12,
            };
            if lower.contains("2.5-flash") || lower.contains("3-flash") || lower.contains("2.5-pro") || lower.contains("1m") {
                score += 14;
            } else if lower.contains("sonnet") {
                score += 8;
            }
            if cost_tier == CostTier::Low {
                score += 6;
            }
            if file_count >= 4 && agent.id == AgentProvider::Gemini {
                score += 6;
            }
        }
        TaskKind::QuickTask => {
            score += match agent.id {
                AgentProvider::Gemini => 24,
                AgentProvider::Grok => 20,
                AgentProvider::Codex => 18,
                AgentProvider::Claude => 16,
                AgentProvider::Cursor => 18,
                AgentProvider::Opencode => 14,
            };
            if cost_tier == CostTier::Low {
                score += 18;
            } else if cost_tier == CostTier::Balanced {
                score += 8;
            } else {
                score -= 10; // avoid expensive heavy models on quick questions
            }
        }
    }

    // Gentle preference for user's already-configured model on ties within the same provider
    if agent.default_model.as_deref() == Some(opt.id.as_str()) {
        score += 3;
    } else if opt.is_default {
        score += 1;
    }

    let reason = build_reason(task, agent, opt, cost_tier);

    ScoredCandidate {
        agent: agent.clone(),
        model_id: opt.id.clone(),
        display_name: opt.display_name.clone(),
        cost_tier,
        score,
        reason,
    }
}

fn build_reason(
    task: TaskKind,
    agent: &AgentInfo,
    opt: &AgentModelOption,
    cost_tier: CostTier,
) -> String {
    match task {
        TaskKind::CodeDebugRefactor => format!(
            "{} ({}) is well-suited for code debugging, refactoring, and targeted edits at {} cost.",
            agent.display_name,
            opt.display_name,
            cost_tier.as_str().to_lowercase()
        ),
        TaskKind::ArchitectureDeep => format!(
            "{} ({}) provides strong multi-step reasoning for system architecture and deep analysis.",
            agent.display_name, opt.display_name
        ),
        TaskKind::LargeContextSummary => format!(
            "{} ({}) handles wide codebase context and summaries quickly at {} cost.",
            agent.display_name,
            opt.display_name,
            cost_tier.as_str().to_lowercase()
        ),
        TaskKind::QuickTask => format!(
            "{} ({}) gives fast responses with low token overhead for concise tasks.",
            agent.display_name, opt.display_name
        ),
    }
}

fn find_current_candidate(
    scored: &[ScoredCandidate],
    active_agents: &[AgentInfo],
    current_agent: Option<AgentProvider>,
) -> Option<ScoredCandidate> {
    let target_provider = current_agent?;
    let info = active_agents.iter().find(|a| a.id == target_provider)?;
    if let Some(ref model_id) = info.default_model {
        let trimmed = model_id.trim();
        if !trimmed.is_empty() {
            if let Some(exact) = scored
                .iter()
                .find(|c| c.agent.id == target_provider && c.model_id == trimmed)
            {
                return Some(exact.clone());
            }
        }
    }
    scored
        .iter()
        .find(|c| c.agent.id == target_provider)
        .cloned()
}

fn is_meaningfully_better(
    best: &ScoredCandidate,
    current_agent: Option<AgentProvider>,
    current_cand: Option<&ScoredCandidate>,
    current_score: i32,
    min_delta: i32,
) -> bool {
    let Some(cur_provider) = current_agent else {
        return true;
    };
    let Some(cur) = current_cand else {
        return true;
    };
    if best.agent.id == cur_provider && best.model_id == cur.model_id {
        return false;
    }
    best.score - current_score >= min_delta
}

fn compare_costs(recommended: CostTier, current: CostTier) -> String {
    match (recommended as i32) - (current as i32) {
        d if d < 0 => "Lower cost".to_string(),
        0 => "Similar cost".to_string(),
        _ => "Higher capability · slightly higher cost".to_string(),
    }
}

fn build_recommendation(
    task: TaskKind,
    scored: &[ScoredCandidate],
    active_agents: &[AgentInfo],
    current_agent: Option<AgentProvider>,
) -> Result<RouteRecommendation, String> {
    let best = scored
        .first()
        .ok_or_else(|| "No candidate models available for routing.".to_string())?;

    let second_other_agent = scored
        .iter()
        .find(|c| c.agent.id != best.agent.id);

    let margin = second_other_agent
        .map(|s| best.score - s.score)
        .unwrap_or(20);

    let confidence = match task {
        TaskKind::QuickTask if margin < 10 => 0.62,
        _ if margin < 8 => 0.64,
        _ if margin < 15 => 0.74,
        _ => 0.88,
    };

    let current_cand = find_current_candidate(scored, active_agents, current_agent);
    let current_score = current_cand.as_ref().map(|c| c.score).unwrap_or(0);
    let current_cost = current_cand
        .as_ref()
        .map(|c| c.cost_tier)
        .unwrap_or(best.cost_tier);
    let is_better = is_meaningfully_better(best, current_agent, current_cand.as_ref(), current_score, 8);

    Ok(RouteRecommendation {
        agent_id: best.agent.id,
        agent_name: best.agent.display_name.clone(),
        model_id: best.model_id.clone(),
        model_display_name: best.display_name.clone(),
        reason: best.reason.clone(),
        cost_comparison: compare_costs(best.cost_tier, current_cost),
        cost_tier: best.cost_tier.as_str().to_string(),
        source: "local".to_string(),
        confidence,
        is_better_than_current: is_better,
        current_agent_id: current_agent,
        current_model_id: current_cand.map(|c| c.model_id),
    })
}

fn find_matching_candidate<'a>(
    scored: &'a [ScoredCandidate],
    provider: AgentProvider,
    model_id: Option<&str>,
) -> Option<&'a ScoredCandidate> {
    if let Some(mid) = model_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(exact) = scored
            .iter()
            .find(|c| c.agent.id == provider && c.model_id.eq_ignore_ascii_case(mid))
        {
            return Some(exact);
        }
    }
    scored.iter().find(|c| c.agent.id == provider)
}

async fn try_ai_router_judge(
    prompt: &str,
    active_agents: &[AgentInfo],
    scored: &[ScoredCandidate],
    selected_files: &[String],
    scope: ExecutionScope,
) -> Option<AiJudgeParsed> {
    if active_agents.len() < 2 {
        return None;
    }

    // Pick fastest low-cost active CLI as the router judge
    let preferred_judge_order = [
        (AgentProvider::Gemini, Some("gemini-2.5-flash")),
        (AgentProvider::Claude, Some("haiku")),
        (AgentProvider::Grok, None),
        (AgentProvider::Cursor, Some("auto")),
        (AgentProvider::Codex, Some("gpt-6-luna")),
        (AgentProvider::Opencode, None),
    ];

    let mut chosen_judge: Option<(&AgentInfo, Option<String>)> = None;
    for (prov, model_hint) in preferred_judge_order {
        if let Some(info) = active_agents
            .iter()
            .find(|a| a.id == prov && a.executable_path.is_some())
        {
            chosen_judge = Some((
                info,
                model_hint.map(ToString::to_string).or_else(|| info.default_model.clone()),
            ));
            break;
        }
    }

    let (judge_agent, judge_model) = chosen_judge?;
    let exe = judge_agent.executable_path.as_ref()?;

    let mut catalog_lines = Vec::new();
    for agent in active_agents {
        let top_models: Vec<String> = scored
            .iter()
            .filter(|c| c.agent.id == agent.id)
            .take(3)
            .map(|c| format!("{} [{} cost]", c.model_id, c.cost_tier.as_str()))
            .collect();
        catalog_lines.push(format!("- {}: {}", agent.id.as_str(), top_models.join(", ")));
    }

    let clipped_prompt: String = prompt.chars().take(600).collect();
    let judge_prompt = format!(
        "You are Synapse's model router. Pick the single best (agent, model) balancing task accuracy and cost.\n\
         Active agents & models:\n{}\n\
         Files attached: {} | Scope: {}\n\
         User prompt:\n{}\n\n\
         Reply ONLY with one raw JSON object: {{\"agent\":\"<id>\",\"model\":\"<model_id>\",\"reason\":\"<short 1-sentence reason>\"}}",
        catalog_lines.join("\n"),
        selected_files.len(),
        scope.as_str(),
        clipped_prompt
    );

    let req = AgentTurnRequest {
        executable_path: PathBuf::from(exe),
        workspace_root: None,
        native_session_id: None,
        prompt: judge_prompt,
        permission_scope: ExecutionScope::ReadOnly,
        model_override: judge_model,
    };

    let (tx, mut rx) = mpsc::channel::<NormalizedAgentEvent>(32);
    let cancel = CancellationToken::new();
    let cancel_timeout = cancel.clone();
    let adapter = get_adapter(judge_agent.id);

    let drain = tokio::spawn(async move {
        let mut text = String::new();
        while let Some(ev) = rx.recv().await {
            if let NormalizedAgentEvent::TextDelta { text: delta } = ev {
                text.push_str(&delta);
            }
        }
        text
    });

    let fut = adapter.execute_turn(req, cancel.clone(), tx);
    let outcome = match tokio::time::timeout(Duration::from_secs(8), fut).await {
        Ok(Ok(out)) => out.final_text,
        _ => {
            cancel_timeout.cancel();
            let _ = drain.await;
            return None;
        }
    };
    let _ = drain.await;

    parse_ai_router_json(&outcome)
}

struct AiJudgeParsed {
    agent: AgentProvider,
    model: Option<String>,
    reason: Option<String>,
}

fn parse_ai_router_json(raw: &str) -> Option<AiJudgeParsed> {
    let start = raw.find('{')?;
    let end = raw.rfind('}')?;
    if end <= start {
        return None;
    }
    let slice = &raw[start..=end];
    let parsed: AiRouterJson = serde_json::from_str(slice).ok()?;
    let agent = AgentProvider::from_str(&parsed.agent)?;
    Some(AiJudgeParsed {
        agent,
        model: parsed.model,
        reason: parsed.reason,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_agent(id: AgentProvider, enabled: bool, status: AgentStatus, model: Option<&str>) -> AgentInfo {
        AgentInfo {
            id,
            display_name: id.display_name().to_string(),
            transport_label: id.transport_label().to_string(),
            status,
            executable_path: Some(format!("/usr/local/bin/{}", id.as_str())),
            custom_executable_path: None,
            version: Some("1.0.0".to_string()),
            authenticated: Some(true),
            status_message: None,
            enabled,
            default_model: model.map(ToString::to_string),
        }
    }

    #[test]
    fn prefers_codex_for_debugging_when_gemini_selected() {
        let agents = vec![
            fake_agent(AgentProvider::Gemini, true, AgentStatus::Available, Some("gemini-2.5-flash")),
            fake_agent(AgentProvider::Codex, true, AgentStatus::Available, Some("gpt-6-luna")),
        ];
        let cache = HashMap::new();
        let rec = recommend_route_local(
            "Fix this Rust compile error and refactor the router tests in src-tauri/src/lib.rs",
            &agents,
            &cache,
            Some(AgentProvider::Gemini),
            &["src-tauri/src/lib.rs".to_string()],
            ExecutionScope::WorkspaceWrite,
        )
        .expect("should recommend");

        assert_eq!(rec.agent_id, AgentProvider::Codex);
        assert!(rec.is_better_than_current);
        assert_eq!(rec.source, "local");
    }

    #[test]
    fn respects_disabled_agents_and_picks_gemini_for_summary() {
        let agents = vec![
            fake_agent(AgentProvider::Gemini, true, AgentStatus::Available, Some("gemini-2.5-flash")),
            fake_agent(AgentProvider::Codex, false, AgentStatus::Available, Some("gpt-6-luna")),
            fake_agent(AgentProvider::Claude, true, AgentStatus::AuthenticationRequired, Some("sonnet")),
        ];
        let cache = HashMap::new();
        let rec = recommend_route_local(
            "Summarize the whole repository architecture across all attached files",
            &agents,
            &cache,
            Some(AgentProvider::Gemini),
            &["a.ts".into(), "b.ts".into(), "c.ts".into(), "d.ts".into()],
            ExecutionScope::ReadOnly,
        )
        .expect("should pick gemini");

        assert_eq!(rec.agent_id, AgentProvider::Gemini);
        assert!(!rec.is_better_than_current);
    }

    #[test]
    fn parses_persian_debug_prompts_and_ai_json() {
        let (kind, _) = classify_task("این باگ کد تایپ‌اسکریپت رو دیباگ و ریفکتور کن", &[], ExecutionScope::WorkspaceWrite);
        assert_eq!(kind, TaskKind::CodeDebugRefactor);

        let parsed = parse_ai_router_json("```json\n{\"agent\":\"codex\",\"model\":\"gpt-6-luna\",\"reason\":\"Best for refactoring\"}\n```")
            .expect("json parses");
        assert_eq!(parsed.agent, AgentProvider::Codex);
        assert_eq!(parsed.model.as_deref(), Some("gpt-6-luna"));
    }
}
