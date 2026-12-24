//! Finds build output of development projects nobody touched in a while. Only folders that a
//! tool can rebuild, and only when the project next to them proves what they are.

use super::{is_real_dir, subfolders, DAY};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const IDLE: Duration = Duration::from_secs(30 * DAY);
const MAX_DEPTH: usize = 6;

pub(super) fn is_output_name(name: &str) -> bool {
    matches!(name, "node_modules" | "target" | "build" | ".dart_tool")
}

/// Build folders below `home`.
pub(super) fn stale_outputs(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    visit(home, 0, &mut found);
    found
}

fn visit(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    // an installed SDK is not a project of the user
    if dir.join("bin/flutter.bat").exists() {
        return;
    }
    for sub in subfolders(dir) {
        let name = sub.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let belongs = match name.as_str() {
            "node_modules" => dir.join("package.json").is_file() && idle(&dir.join("package.json")),
            "target" => is_cargo_target(&sub),
            "build" | ".dart_tool" => dir.join("pubspec.yaml").is_file() && idle(&dir.join("pubspec.yaml")),
            _ => false,
        };
        if belongs {
            if is_real_dir(&sub) && idle(&sub) && subfolders(&sub).iter().all(|c| idle(c)) {
                found.push(sub);
            }
        } else if depth < MAX_DEPTH && !is_output_name(&name) && !skipped(&name) {
            visit(&sub, depth + 1, found);
        }
    }
}

fn skipped(name: &str) -> bool {
    name == "appdata" || name == "scoop" || name.starts_with('.') || name.starts_with('$')
}

/// Cargo marks its output folders with this file.
fn is_cargo_target(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("CACHEDIR.TAG")).is_ok_and(|t| t.starts_with("Signature: 8a477f597d28d172789f06886806bc55"))
}

fn idle(path: &Path) -> bool {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age >= IDLE)
}
