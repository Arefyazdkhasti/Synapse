use crate::adapters::resolve_executable;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedFileTarget {
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

pub fn parse_file_target(
    raw: &str,
    explicit_line: Option<u32>,
    explicit_col: Option<u32>,
) -> ParsedFileTarget {
    let mut s = raw.trim().to_string();
    if let Some(stripped) = s.strip_prefix("file://") {
        s = stripped.to_string();
    }
    s = percent_decode_utf8(&s);

    let mut line = explicit_line;
    let mut column = explicit_col;

    // Strip #L15 or #L15-L20 or #L15C3
    if let Some(hash_idx) = s.rfind('#') {
        let frag = &s[hash_idx + 1..];
        if let Some((l, c)) = parse_hash_fragment(frag) {
            if line.is_none() {
                line = Some(l);
            }
            if column.is_none() {
                column = c;
            }
            s.truncate(hash_idx);
        }
    }

    // Strip trailing :line or :line:col
    if let Some((base, l, c)) = strip_colon_line_col(&s) {
        if line.is_none() {
            line = Some(l);
        }
        if column.is_none() {
            column = c;
        }
        s = base;
    }

    ParsedFileTarget {
        path: s,
        line,
        column,
    }
}

fn parse_hash_fragment(frag: &str) -> Option<(u32, Option<u32>)> {
    let f = frag.trim();
    let rest = f.strip_prefix('L').or_else(|| f.strip_prefix('l'))?;
    let first_part = rest.split('-').next()?.trim();
    if let Some((l_str, c_str)) = first_part.split_once(['C', 'c', ':']) {
        let l = l_str.parse::<u32>().ok()?;
        let c = c_str.parse::<u32>().ok();
        Some((l, c))
    } else {
        let l = first_part.parse::<u32>().ok()?;
        Some((l, None))
    }
}

fn strip_colon_line_col(s: &str) -> Option<(String, u32, Option<u32>)> {
    let (before_last, last) = s.rsplit_once(':')?;
    let last_num = last.parse::<u32>().ok()?;
    if let Some((before_second, mid)) = before_last.rsplit_once(':') {
        if let Ok(line_num) = mid.parse::<u32>() {
            if !before_second.is_empty() {
                return Some((before_second.to_string(), line_num, Some(last_num)));
            }
        }
    }
    if !before_last.is_empty() {
        return Some((before_last.to_string(), last_num, None));
    }
    None
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn resolve_target_path(raw_path: &str, workspace_root: Option<&str>) -> Result<PathBuf, String> {
    let expanded = if let Some(rest) = raw_path.strip_prefix("~/") {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "Could not resolve HOME directory".to_string())?;
        home.join(rest)
    } else {
        PathBuf::from(raw_path)
    };

    if expanded.is_absolute() {
        if expanded.exists() {
            return Ok(expanded);
        }
        return Err(format!("File not found: {}", expanded.display()));
    }

    if let Some(root) = workspace_root.map(str::trim).filter(|s| !s.is_empty()) {
        let root_path = Path::new(root);
        let direct = root_path.join(&expanded);
        if direct.exists() {
            return Ok(direct);
        }
        if let Some(parent) = root_path.parent() {
            let sibling = parent.join(&expanded);
            if sibling.exists() {
                return Ok(sibling);
            }
        }
    }

    Err(format!("File path not found: {}", expanded.display()))
}

fn format_goto_arg(path: &Path, line: Option<u32>, column: Option<u32>) -> String {
    match (line, column) {
        (Some(l), Some(c)) => format!("{}:{}:{}", path.display(), l, c),
        (Some(l), None) => format!("{}:{}", path.display(), l),
        _ => path.display().to_string(),
    }
}

fn find_cli_candidate(names: &[&str], app_bins: &[&str]) -> Option<PathBuf> {
    for name in names {
        if let Ok(p) = resolve_executable(name, None) {
            return Some(p);
        }
    }
    for bin in app_bins {
        let p = PathBuf::from(bin);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn spawn_goto_cli(cli: &Path, goto_arg: &str, use_goto_flag: bool) -> Result<(), String> {
    let mut cmd = Command::new(cli);
    if use_goto_flag {
        cmd.arg("--goto");
    }
    cmd.arg(goto_arg)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Failed to launch {}: {e}", cli.display()))
}

fn open_with_macos_app(app_name: &str, path: &Path) -> Result<(), String> {
    let status = Command::new("open")
        .arg("-a")
        .arg(app_name)
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{app_name} is not installed or could not be opened"))
    }
}

pub fn open_file_in_editor(
    raw: &str,
    explicit_line: Option<u32>,
    explicit_col: Option<u32>,
    workspace_root: Option<&str>,
    preferred_editor: Option<&str>,
) -> Result<String, String> {
    let parsed = parse_file_target(raw, explicit_line, explicit_col);
    if parsed.path.trim().is_empty() {
        return Err("File path is empty".to_string());
    }
    let resolved = resolve_target_path(&parsed.path, workspace_root)?;
    let goto_arg = format_goto_arg(&resolved, parsed.line, parsed.column);
    let choice = preferred_editor.unwrap_or("auto").trim().to_lowercase();

    match choice.as_str() {
        "vscode" => {
            if let Some(cli) = find_cli_candidate(
                &["code"],
                &["/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("VS Code".to_string());
            }
            open_with_macos_app("Visual Studio Code", &resolved)?;
            Ok("VS Code".to_string())
        }
        "cursor" => {
            if let Some(cli) = find_cli_candidate(
                &["cursor"],
                &["/Applications/Cursor.app/Contents/Resources/app/bin/cursor"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Cursor".to_string());
            }
            open_with_macos_app("Cursor", &resolved)?;
            Ok("Cursor".to_string())
        }
        "antigravity_ide" => {
            if let Some(cli) = find_cli_candidate(
                &["antigravity-ide"],
                &["/Applications/Antigravity IDE.app/Contents/Resources/app/bin/antigravity-ide"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Antigravity IDE".to_string());
            }
            open_with_macos_app("Antigravity IDE", &resolved)?;
            Ok("Antigravity IDE".to_string())
        }
        "antigravity" => {
            if let Some(cli) = find_cli_candidate(
                &["antigravity"],
                &["/Applications/Antigravity.app/Contents/Resources/app/bin/antigravity"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Antigravity".to_string());
            }
            open_with_macos_app("Antigravity", &resolved)?;
            Ok("Antigravity".to_string())
        }
        "windsurf" => {
            if let Some(cli) = find_cli_candidate(
                &["windsurf"],
                &["/Applications/Windsurf.app/Contents/Resources/app/bin/windsurf"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Windsurf".to_string());
            }
            open_with_macos_app("Windsurf", &resolved)?;
            Ok("Windsurf".to_string())
        }
        "zed" => {
            if let Some(cli) = find_cli_candidate(&["zed"], &[]) {
                spawn_goto_cli(&cli, &goto_arg, false)?;
                return Ok("Zed".to_string());
            }
            open_with_macos_app("Zed", &resolved)?;
            Ok("Zed".to_string())
        }
        "xcode" => {
            if let Some(line) = parsed.line {
                if let Ok(cli) = resolve_executable("xed", None) {
                    Command::new(cli)
                        .arg("--line")
                        .arg(line.to_string())
                        .arg(&resolved)
                        .spawn()
                        .map_err(|e| e.to_string())?;
                    return Ok("Xcode".to_string());
                }
            }
            open_with_macos_app("Xcode", &resolved)?;
            Ok("Xcode".to_string())
        }
        "default" => {
            Command::new("open")
                .arg(&resolved)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("macOS Default".to_string())
        }
        _ => {
            // Auto order: CLI editors supporting exact :line:col jump first, then GUI apps, then macOS open
            if let Some(cli) = find_cli_candidate(
                &["cursor"],
                &["/Applications/Cursor.app/Contents/Resources/app/bin/cursor"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Cursor".to_string());
            }
            if let Some(cli) = find_cli_candidate(
                &["antigravity-ide"],
                &["/Applications/Antigravity IDE.app/Contents/Resources/app/bin/antigravity-ide"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Antigravity IDE".to_string());
            }
            if let Some(cli) = find_cli_candidate(
                &["code"],
                &["/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("VS Code".to_string());
            }
            if let Some(cli) = find_cli_candidate(
                &["windsurf"],
                &["/Applications/Windsurf.app/Contents/Resources/app/bin/windsurf"],
            ) {
                spawn_goto_cli(&cli, &goto_arg, true)?;
                return Ok("Windsurf".to_string());
            }
            if let Some(cli) = find_cli_candidate(&["zed"], &[]) {
                spawn_goto_cli(&cli, &goto_arg, false)?;
                return Ok("Zed".to_string());
            }
            for app in ["Antigravity", "Visual Studio Code", "Cursor"] {
                if Path::new(&format!("/Applications/{app}.app")).exists()
                    && open_with_macos_app(app, &resolved).is_ok()
                {
                    return Ok(app.to_string());
                }
            }
            Command::new("open")
                .arg(&resolved)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok("macOS Default".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_file_target;

    #[test]
    fn parses_markdown_and_file_uri_line_references() {
        let a = parse_file_target(
            "/Users/developer/Projects/sample-app/src/lib/res/enum/campaign_status.dart:15",
            None,
            None,
        );
        assert_eq!(
            a.path,
            "/Users/developer/Projects/sample-app/src/lib/res/enum/campaign_status.dart"
        );
        assert_eq!(a.line, Some(15));
        assert_eq!(a.column, None);

        let b = parse_file_target("file:///Users/developer/My%20App/main.rs#L42-L50", None, None);
        assert_eq!(b.path, "/Users/developer/My App/main.rs");
        assert_eq!(b.line, Some(42));

        let c = parse_file_target("src/main.ts:10:4", None, None);
        assert_eq!(c.path, "src/main.ts");
        assert_eq!(c.line, Some(10));
        assert_eq!(c.column, Some(4));
    }
}
