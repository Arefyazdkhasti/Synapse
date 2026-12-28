use crate::domain::{AgentProvider, ExecutionScope};

#[derive(Debug, Clone)]
pub struct ParsedDelegation {
    pub target_agent: AgentProvider,
    pub scope: ExecutionScope,
    pub reason: String,
    pub task: String,
    pub files: Vec<String>,
}

/// Extracts `<synapse_delegate to="..." scope="...">...</synapse_delegate>` blocks
/// from an agent's final response text. Returns `(cleaned_text, parsed_delegations)`.
pub fn extract_delegations(raw_text: &str) -> (String, Vec<ParsedDelegation>) {
    let mut delegations = Vec::new();
    let mut cleaned = String::with_capacity(raw_text.len());
    let mut cursor = 0;

    while let Some(rel_start) = raw_text[cursor..].find("<synapse_delegate") {
        let abs_start = cursor + rel_start;
        cleaned.push_str(&raw_text[cursor..abs_start]);

        let Some(tag_close_rel) = raw_text[abs_start..].find('>') else {
            cleaned.push_str(&raw_text[abs_start..]);
            cursor = raw_text.len();
            break;
        };
        let header_end = abs_start + tag_close_rel;
        let attrs = &raw_text[abs_start..header_end];

        let Some(end_tag_rel) = raw_text[header_end + 1..].find("</synapse_delegate>") else {
            cleaned.push_str(&raw_text[abs_start..]);
            cursor = raw_text.len();
            break;
        };
        let body_start = header_end + 1;
        let body_end = body_start + end_tag_rel;
        let body = &raw_text[body_start..body_end];

        if let Some(target_str) = extract_attr(attrs, "to") {
            if let Some(target_agent) = AgentProvider::from_str(&target_str) {
                let scope = extract_attr(attrs, "scope")
                    .map(|s| ExecutionScope::from_str(&s))
                    .unwrap_or(ExecutionScope::ReadOnly);
                let reason = extract_tag(body, "reason").unwrap_or_else(|| {
                    format!("Requesting technical collaboration from {}", target_agent.display_name())
                });
                let task = extract_tag(body, "task").unwrap_or_else(|| body.trim().to_string());
                let files = extract_tag(body, "files")
                    .map(|f| {
                        f.split([',', '\n'])
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();

                if !task.is_empty() {
                    delegations.push(ParsedDelegation {
                        target_agent,
                        scope,
                        reason,
                        task,
                        files,
                    });
                }
            }
        }

        cursor = body_end + "</synapse_delegate>".len();
    }

    if cursor < raw_text.len() {
        cleaned.push_str(&raw_text[cursor..]);
    }

    (cleaned.trim().to_string(), delegations)
}

fn extract_attr(attrs: &str, name: &str) -> Option<String> {
    let double_key = format!("{name}=\"");
    if let Some(idx) = attrs.find(&double_key) {
        let rest = &attrs[idx + double_key.len()..];
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].trim().to_string());
        }
    }
    let single_key = format!("{name}='");
    if let Some(idx) = attrs.find(&single_key) {
        let rest = &attrs[idx + single_key.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(rest[..end].trim().to_string());
        }
    }
    None
}

fn extract_tag(body: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = body.find(&open)? + open.len();
    let end = body[start..].find(&close)? + start;
    let val = body[start..end].trim().to_string();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_delegation_block_and_cleans_text() {
        let raw = r#"Architecture analysis completed.

<synapse_delegate to="codex" scope="read-only">
  <reason>Independent validation of Router layer</reason>
  <task>Inspect circular dependencies in lib/core/router.dart</task>
  <files>lib/core/router.dart, lib/features/checkout/routes.dart</files>
</synapse_delegate>"#;

        let (clean, parsed) = extract_delegations(raw);
        assert_eq!(clean, "Architecture analysis completed.");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].target_agent, AgentProvider::Codex);
        assert_eq!(parsed[0].scope, ExecutionScope::ReadOnly);
        assert_eq!(parsed[0].files.len(), 2);
    }
}
