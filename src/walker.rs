use std::path::{Path, PathBuf};

use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;

use crate::error::{EdmError, Result};

const BUILTIN_SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "vendor",
    ".tmp",
    ".pnpm",
];

const AI_POLLUTION_FILES: &[&str] = &[
    "agents.md",
    "claude.md",
    "gemini.md",
    "copilot.md",
    ".cursorrules",
    ".windsurfrules",
    ".clinerules",
];

#[derive(Debug, Default)]
pub struct WalkResult {
    /// Markdown files relative to scan root (excluding AI pollution files).
    pub markdown_files: Vec<PathBuf>,
    /// Detected AI tool instruction files relative to scan root.
    pub ai_pollution_files: Vec<PathBuf>,
}

pub fn to_posix_string(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn is_ai_pollution_filename(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    AI_POLLUTION_FILES.iter().any(|&p| p == lower)
}

pub fn build_ignore_set(patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for raw in patterns {
        let normalized = raw.replace('\\', "/");
        let glob = Glob::new(&normalized).map_err(|source| EdmError::InvalidGlob {
            pattern: raw.clone(),
            source,
        })?;
        builder.add(glob);
        // If user passes a directory name like "plugins" or "plugins/", also ignore everything under it.
        if !normalized.contains('*') {
            let trimmed = normalized.trim_end_matches('/');
            if !trimmed.is_empty() {
                if let Ok(sub_glob) = Glob::new(&format!("{trimmed}/**")) {
                    builder.add(sub_glob);
                }
            }
        }
    }
    builder.build().map_err(|source| EdmError::InvalidGlob {
        pattern: patterns.join(","),
        source,
    })
}

pub fn walk_workspace(root: &Path, ignore_patterns: &[String]) -> Result<WalkResult> {
    if !root.exists() {
        return Err(EdmError::PathNotFound(root.to_path_buf()));
    }
    if !root.is_dir() {
        return Err(EdmError::NotADirectory(root.to_path_buf()));
    }

    let ignore_set = build_ignore_set(ignore_patterns)?;
    let root_owned = root.to_path_buf();

    let mut builder = WalkBuilder::new(root);
    builder
        .hidden(false)
        .require_git(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .parents(true);

    let ignore_for_filter = ignore_set.clone();
    builder.filter_entry(move |entry| {
        if entry.depth() == 0 {
            return true;
        }
        let name = entry.file_name().to_string_lossy();
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false)
            && BUILTIN_SKIP_DIRS.iter().any(|&skip| skip == name.as_ref())
        {
            return false;
        }
        if let Ok(rel) = entry.path().strip_prefix(&root_owned) {
            let rel_posix = to_posix_string(rel);
            if ignore_for_filter.is_match(&rel_posix) {
                return false;
            }
        }
        true
    });

    let mut result = WalkResult::default();
    for entry_res in builder.build() {
        let entry = match entry_res {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let rel = match entry.path().strip_prefix(root) {
            Ok(r) => r.to_path_buf(),
            Err(_) => continue,
        };
        let file_name = entry.file_name().to_string_lossy();
        if is_ai_pollution_filename(&file_name) {
            result.ai_pollution_files.push(rel);
            continue;
        }
        if entry
            .path()
            .extension()
            .map(|e| e.eq_ignore_ascii_case("md"))
            .unwrap_or(false)
        {
            result.markdown_files.push(rel);
        }
    }

    result.markdown_files.sort();
    result.ai_pollution_files.sort();
    Ok(result)
}
