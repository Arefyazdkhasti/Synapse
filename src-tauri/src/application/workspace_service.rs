use crate::domain::Workspace;
use crate::infrastructure::repositories::Repository;
use std::path::Path;

pub async fn create_workspace(repo: &Repository, root_path: &str) -> Result<Workspace, String> {
    let path = Path::new(root_path);
    if !path.is_dir() {
        return Err(format!("Selected directory is not valid: {root_path}"));
    }

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Workspace");

    let tag = detect_project_tag(path);

    repo.create_or_get_workspace(name, root_path, tag.as_deref())
        .await
        .map_err(|e| e.to_string())
}

pub fn list_workspace_files(root_path: &str, limit: usize) -> Result<Vec<String>, String> {
    let root = Path::new(root_path);
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut results = Vec::new();
    walk_dir(root, root, &mut results, limit, 0);
    results.sort();
    Ok(results)
}

fn walk_dir(root: &Path, current: &Path, out: &mut Vec<String>, limit: usize, depth: usize) {
    if out.len() >= limit || depth > 5 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(
                name.as_str(),
                "node_modules" | "target" | "dist" | "build" | ".dart_tool" | "__pycache__"
            )
        {
            continue;
        }
        if path.is_dir() {
            walk_dir(root, &path, out, limit, depth + 1);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().to_string());
            }
        }
    }
}

fn detect_project_tag(path: &Path) -> Option<String> {
    if path.join("pubspec.yaml").is_file() {
        return Some("Flutter".to_string());
    }
    if path.join("Cargo.toml").is_file() {
        return Some("Rust".to_string());
    }
    if path.join("package.json").is_file() {
        return Some("TypeScript".to_string());
    }
    if path.join("pyproject.toml").is_file() || path.join("requirements.txt").is_file() {
        return Some("Python".to_string());
    }
    if path.join("go.mod").is_file() {
        return Some("Go".to_string());
    }
    None
}
