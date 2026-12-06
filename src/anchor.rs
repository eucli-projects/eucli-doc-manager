use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{EdmError, Result};
use crate::git;
use crate::markdown::{parse_anchor_comment_body, parse_markdown, ParsedAnchor};
use crate::model::{Diagnostic, RuleId, Severity};
use crate::walker::{to_posix_string, walk_workspace};

#[derive(Debug, Clone, Serialize)]
pub struct AnchorDiffEntry {
    pub doc: String,
    pub line: usize,
    pub target_file: String,
    pub anchored_commit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_commit: Option<String>,
    pub dirty: bool,
    pub diff: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncChange {
    pub doc: String,
    pub line: usize,
    pub target_file: String,
    pub old_commit: String,
    pub new_commit: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PinChange {
    pub doc: String,
    pub target_file: String,
    pub commit: String,
    pub action: String, // "added" or "updated" or "unchanged"
}

pub fn check_doc_anchors(
    doc_rel_display: &str,
    anchors: &[ParsedAnchor],
    git_root: Option<&Path>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<usize> {
    let mut checked = 0usize;

    for anchor in anchors {
        checked += 1;
        match anchor {
            ParsedAnchor::Invalid { line, raw, reason } => {
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    rule: RuleId::InvalidAnchor,
                    file: doc_rel_display.to_string(),
                    line: Some(*line),
                    message: format!("malformed dependency anchor ({reason})"),
                    target: Some(raw.clone()),
                });
            }
            ParsedAnchor::Valid { line, path, commit } => {
                let Some(repo_root) = git_root else {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        rule: RuleId::InvalidAnchor,
                        file: doc_rel_display.to_string(),
                        line: Some(*line),
                        message: "dependency anchor requires a git repository".to_string(),
                        target: Some(path.clone()),
                    });
                    continue;
                };

                let target_on_disk = repo_root.join(path);
                if !target_on_disk.is_file() {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        rule: RuleId::AnchorMissingFile,
                        file: doc_rel_display.to_string(),
                        line: Some(*line),
                        message: format!("anchored file does not exist: {path}"),
                        target: Some(path.clone()),
                    });
                    continue;
                }

                let resolved = git::resolve_commit(repo_root, commit)?;
                let Some(resolved_full) = resolved else {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Error,
                        rule: RuleId::AnchorInvalidCommit,
                        file: doc_rel_display.to_string(),
                        line: Some(*line),
                        message: format!("commit '{commit}' not found in git history"),
                        target: Some(format!("{path} @ {commit}")),
                    });
                    continue;
                };

                let latest = git::latest_commit_for_file(repo_root, path)?;
                match latest {
                    None => {
                        diagnostics.push(Diagnostic {
                            severity: Severity::Warning,
                            rule: RuleId::AnchorDirty,
                            file: doc_rel_display.to_string(),
                            line: Some(*line),
                            message: format!(
                                "anchored file '{path}' has no git commit history yet"
                            ),
                            target: Some(path.clone()),
                        });
                    }
                    Some(ref latest_full) if latest_full != &resolved_full => {
                        diagnostics.push(Diagnostic {
                            severity: Severity::Warning,
                            rule: RuleId::AnchorStale,
                            file: doc_rel_display.to_string(),
                            line: Some(*line),
                            message: format!(
                                "anchored file '{path}' changed since {} (latest commit: {})",
                                git::short_hash(&resolved_full),
                                git::short_hash(latest_full)
                            ),
                            target: Some(format!(
                                "{path} @ {} -> {}",
                                git::short_hash(&resolved_full),
                                git::short_hash(latest_full)
                            )),
                        });
                    }
                    _ => {}
                }

                if git::is_file_dirty(repo_root, path)? {
                    diagnostics.push(Diagnostic {
                        severity: Severity::Warning,
                        rule: RuleId::AnchorDirty,
                        file: doc_rel_display.to_string(),
                        line: Some(*line),
                        message: format!(
                            "anchored file '{path}' has uncommitted working-tree changes"
                        ),
                        target: Some(path.clone()),
                    });
                }
            }
        }
    }

    Ok(checked)
}

fn collect_target_markdown_files(
    target: &Path,
    ignore_patterns: &[String],
) -> Result<(PathBuf, Vec<PathBuf>)> {
    if !target.exists() {
        return Err(EdmError::PathNotFound(target.to_path_buf()));
    }
    if target.is_file() {
        let base = target.parent().unwrap_or(Path::new(".")).to_path_buf();
        return Ok((base, vec![target.to_path_buf()]));
    }
    let walk = walk_workspace(target, ignore_patterns)?;
    let full_paths = walk
        .markdown_files
        .into_iter()
        .map(|rel| target.join(rel))
        .collect();
    Ok((target.to_path_buf(), full_paths))
}

pub fn collect_anchor_diffs(
    target: &Path,
    ignore_patterns: &[String],
) -> Result<Vec<AnchorDiffEntry>> {
    let (base_dir, docs) = collect_target_markdown_files(target, ignore_patterns)?;
    let git_root = git::find_repo_root(&base_dir)?
        .ok_or_else(|| EdmError::NotAGitRepo(base_dir.clone()))?;

    let mut entries = Vec::new();
    for doc_path in docs {
        let content = fs::read_to_string(&doc_path).map_err(|source| EdmError::Io {
            path: doc_path.clone(),
            source,
        })?;
        let parsed = parse_markdown(&content);
        let doc_display = doc_path
            .strip_prefix(&base_dir)
            .map(to_posix_string)
            .unwrap_or_else(|_| doc_path.display().to_string());

        for anchor in parsed.anchors {
            if let ParsedAnchor::Valid { line, path, commit } = anchor {
                let Some(resolved_full) = git::resolve_commit(&git_root, &commit)? else {
                    continue;
                };
                let latest = git::latest_commit_for_file(&git_root, &path)?;
                let dirty = git::is_file_dirty(&git_root, &path)?;
                let is_stale = latest
                    .as_deref()
                    .map(|l| l != resolved_full.as_str())
                    .unwrap_or(false);

                if is_stale || dirty {
                    let diff_text = git::diff_file_since(&git_root, &resolved_full, &path, dirty)?;
                    entries.push(AnchorDiffEntry {
                        doc: doc_display.clone(),
                        line,
                        target_file: path,
                        anchored_commit: git::short_hash(&resolved_full).to_string(),
                        latest_commit: latest.map(|h| git::short_hash(&h).to_string()),
                        dirty,
                        diff: diff_text,
                    });
                }
            }
        }
    }

    Ok(entries)
}

pub fn sync_anchors(
    target: &Path,
    ignore_patterns: &[String],
    dry_run: bool,
) -> Result<Vec<SyncChange>> {
    let (base_dir, docs) = collect_target_markdown_files(target, ignore_patterns)?;
    let git_root = git::find_repo_root(&base_dir)?
        .ok_or_else(|| EdmError::NotAGitRepo(base_dir.clone()))?;

    let mut all_changes = Vec::new();

    for doc_path in docs {
        let content = fs::read_to_string(&doc_path).map_err(|source| EdmError::Io {
            path: doc_path.clone(),
            source,
        })?;
        let line_ending = detect_line_ending(&content);
        let has_trailing_newline = content.ends_with('\n');
        let doc_display = doc_path
            .strip_prefix(&base_dir)
            .map(to_posix_string)
            .unwrap_or_else(|_| doc_path.display().to_string());

        let mut new_lines = Vec::new();
        let mut modified = false;
        let mut in_fence: Option<(char, usize)> = None;

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed_start = raw_line.trim_start();

            if let Some((fence_ch, fence_len)) = in_fence {
                if is_closing_fence(trimmed_start, fence_ch, fence_len) {
                    in_fence = None;
                }
                new_lines.push(raw_line.to_string());
                continue;
            } else if let Some(fence) = detect_opening_fence(trimmed_start) {
                in_fence = Some(fence);
                new_lines.push(raw_line.to_string());
                continue;
            }

            let updated_line = rewrite_line_anchors(
                raw_line,
                line_no,
                &doc_display,
                &git_root,
                &mut all_changes,
            )?;
            if updated_line != raw_line {
                modified = true;
            }
            new_lines.push(updated_line);
        }

        if modified && !dry_run {
            let mut joined = new_lines.join(line_ending);
            if has_trailing_newline {
                joined.push_str(line_ending);
            }
            fs::write(&doc_path, joined).map_err(|source| EdmError::Io {
                path: doc_path.clone(),
                source,
            })?;
        }
    }

    Ok(all_changes)
}

pub fn pin_files(doc_path: &Path, files: &[PathBuf], dry_run: bool) -> Result<Vec<PinChange>> {
    if !doc_path.exists() {
        return Err(EdmError::PathNotFound(doc_path.to_path_buf()));
    }
    if !doc_path.is_file() {
        return Err(EdmError::NotAFile(doc_path.to_path_buf()));
    }

    let git_root = git::find_repo_root(doc_path)?
        .ok_or_else(|| EdmError::NotAGitRepo(doc_path.to_path_buf()))?;

    let mut targets: Vec<(String, String)> = Vec::new();
    let mut target_map: HashMap<String, String> = HashMap::new();

    for file in files {
        if !file.exists() {
            return Err(EdmError::PathNotFound(file.clone()));
        }
        let rel = git::repo_relative_posix(&git_root, file)?;
        let latest = git::latest_commit_for_file(&git_root, &rel)?
            .ok_or_else(|| EdmError::FileUncommitted { path: rel.clone() })?;
        let short = git::short_hash(&latest).to_string();
        if !target_map.contains_key(&rel) {
            target_map.insert(rel.clone(), short.clone());
            targets.push((rel, short));
        }
    }

    let content = fs::read_to_string(doc_path).map_err(|source| EdmError::Io {
        path: doc_path.to_path_buf(),
        source,
    })?;
    let line_ending = detect_line_ending(&content);
    let doc_display = git::repo_relative_posix(&git_root, doc_path)
        .unwrap_or_else(|_| doc_path.display().to_string());

    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut changes = Vec::new();
    let mut new_lines = Vec::new();
    let mut modified = false;
    let mut in_fence: Option<(char, usize)> = None;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed_start = raw_line.trim_start();

        if let Some((fence_ch, fence_len)) = in_fence {
            if is_closing_fence(trimmed_start, fence_ch, fence_len) {
                in_fence = None;
            }
            new_lines.push(raw_line.to_string());
            continue;
        } else if let Some(fence) = detect_opening_fence(trimmed_start) {
            in_fence = Some(fence);
            new_lines.push(raw_line.to_string());
            continue;
        }

        let updated = update_pinned_targets_on_line(
            raw_line,
            line_no,
            &doc_display,
            &target_map,
            &mut seen,
            &mut changes,
        );
        if updated != raw_line {
            modified = true;
        }
        new_lines.push(updated);
    }

    let mut to_append = Vec::new();
    for (rel, commit) in targets {
        if !seen.contains_key(&rel) {
            to_append.push(format!("<!-- edm-dep: {rel} @ {commit} -->"));
            changes.push(PinChange {
                doc: doc_display.clone(),
                target_file: rel,
                commit,
                action: "added".to_string(),
            });
        }
    }

    if !to_append.is_empty() {
        modified = true;
        if let Some(last) = new_lines.last() {
            if !last.trim().is_empty() && !last.trim_start().starts_with("<!-- edm-dep:") {
                new_lines.push(String::new());
            }
        }
        new_lines.extend(to_append);
    }

    if modified && !dry_run {
        let mut out = new_lines.join(line_ending);
        out.push_str(line_ending);
        fs::write(doc_path, out).map_err(|source| EdmError::Io {
            path: doc_path.to_path_buf(),
            source,
        })?;
    }

    Ok(changes)
}

fn rewrite_line_anchors(
    line: &str,
    line_no: usize,
    doc_display: &str,
    git_root: &Path,
    changes: &mut Vec<SyncChange>,
) -> Result<String> {
    if !line.contains("<!--") {
        return Ok(line.to_string());
    }

    let mut result = String::with_capacity(line.len());
    let mut rest = line;

    while let Some(start) = rest.find("<!--") {
        let prefix = &rest[..start];
        // Skip comments embedded inside an odd number of backticks on the prefix (inline code).
        if count_unpaired_backticks(&result, prefix) {
            result.push_str(&rest[..start + 4]);
            rest = &rest[start + 4..];
            continue;
        }

        result.push_str(prefix);
        let after_start = &rest[start + 4..];
        let Some(end) = after_start.find("-->") else {
            result.push_str("<!--");
            result.push_str(after_start);
            return Ok(result);
        };

        let body = &after_start[..end];
        if let Some(ParsedAnchor::Valid { path, commit, .. }) =
            parse_anchor_comment_body(body, line_no)
        {
            let latest = git::latest_commit_for_file(git_root, &path)?;
            let resolved = git::resolve_commit(git_root, &commit)?;

            if let Some(latest_full) = latest {
                let latest_short = git::short_hash(&latest_full).to_string();
                let is_different = match resolved {
                    Some(ref res_full) => res_full != &latest_full,
                    None => true,
                };
                if is_different {
                    result.push_str(&format!("<!-- edm-dep: {path} @ {latest_short} -->"));
                    changes.push(SyncChange {
                        doc: doc_display.to_string(),
                        line: line_no,
                        target_file: path,
                        old_commit: commit,
                        new_commit: latest_short,
                    });
                    rest = &after_start[end + 3..];
                    continue;
                }
            }
        }

        result.push_str("<!--");
        result.push_str(body);
        result.push_str("-->");
        rest = &after_start[end + 3..];
    }

    result.push_str(rest);
    Ok(result)
}

fn update_pinned_targets_on_line(
    line: &str,
    line_no: usize,
    doc_display: &str,
    target_map: &HashMap<String, String>,
    seen: &mut HashMap<String, bool>,
    changes: &mut Vec<PinChange>,
) -> String {
    if !line.contains("<!--") {
        return line.to_string();
    }

    let mut result = String::with_capacity(line.len());
    let mut rest = line;

    while let Some(start) = rest.find("<!--") {
        let prefix = &rest[..start];
        if count_unpaired_backticks(&result, prefix) {
            result.push_str(&rest[..start + 4]);
            rest = &rest[start + 4..];
            continue;
        }
        result.push_str(prefix);
        let after_start = &rest[start + 4..];
        let Some(end) = after_start.find("-->") else {
            result.push_str("<!--");
            result.push_str(after_start);
            return result;
        };

        let body = &after_start[..end];
        if let Some(ParsedAnchor::Valid { path, commit, .. }) =
            parse_anchor_comment_body(body, line_no)
        {
            if let Some(new_commit) = target_map.get(&path) {
                seen.insert(path.clone(), true);
                if commit != *new_commit {
                    result.push_str(&format!("<!-- edm-dep: {path} @ {new_commit} -->"));
                    changes.push(PinChange {
                        doc: doc_display.to_string(),
                        target_file: path,
                        commit: new_commit.clone(),
                        action: "updated".to_string(),
                    });
                } else {
                    result.push_str("<!--");
                    result.push_str(body);
                    result.push_str("-->");
                    changes.push(PinChange {
                        doc: doc_display.to_string(),
                        target_file: path,
                        commit: new_commit.clone(),
                        action: "unchanged".to_string(),
                    });
                }
                rest = &after_start[end + 3..];
                continue;
            }
        }

        result.push_str("<!--");
        result.push_str(body);
        result.push_str("-->");
        rest = &after_start[end + 3..];
    }

    result.push_str(rest);
    result
}

fn count_unpaired_backticks(a: &str, b: &str) -> bool {
    let total = a.bytes().filter(|&c| c == b'`').count()
        + b.bytes().filter(|&c| c == b'`').count();
    total % 2 == 1
}

fn detect_line_ending(content: &str) -> &'static str {
    if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn detect_opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        if first == '`' && trimmed[count..].contains('`') {
            return None;
        }
        Some((first, count))
    } else {
        None
    }
}

fn is_closing_fence(trimmed: &str, fence_ch: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_ch).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}
