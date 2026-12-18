use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{EdmError, Result};

fn run_git(dir: &Path, args: &[&str]) -> Result<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| EdmError::GitCommand {
            args: args.join(" "),
            message: e.to_string(),
        })
}

pub fn find_repo_root(path: &Path) -> Result<Option<PathBuf>> {
    let dir = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let output = run_git(dir, &["rev-parse", "--show-toplevel"])?;
    if !output.status.success() {
        return Ok(None);
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(raw)))
}

pub fn resolve_commit(repo_root: &Path, rev: &str) -> Result<Option<String>> {
    let spec = format!("{rev}^{{commit}}");
    let output = run_git(repo_root, &["rev-parse", "--verify", "--quiet", &spec])?;
    if !output.status.success() {
        return Ok(None);
    }
    let hash = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if hash.is_empty() {
        Ok(None)
    } else {
        Ok(Some(hash.to_ascii_lowercase()))
    }
}

pub fn latest_commit_for_file(repo_root: &Path, rel_posix_path: &str) -> Result<Option<String>> {
    let output = run_git(
        repo_root,
        &["log", "-n", "1", "--format=%H", "--", rel_posix_path],
    )?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        // Empty repo with no commits yet fails with "does not have any commits yet".
        if stderr.contains("does not have any commits yet")
            || stderr.contains("bad default revision")
        {
            return Ok(None);
        }
        return Err(EdmError::GitCommand {
            args: format!("log -n 1 --format=%H -- {rel_posix_path}"),
            message: stderr,
        });
    }
    let hash = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if hash.is_empty() {
        Ok(None)
    } else {
        Ok(Some(hash.to_ascii_lowercase()))
    }
}

pub fn is_file_dirty(repo_root: &Path, rel_posix_path: &str) -> Result<bool> {
    let output = run_git(repo_root, &["status", "--porcelain", "--", rel_posix_path])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(EdmError::GitCommand {
            args: format!("status --porcelain -- {rel_posix_path}"),
            message: stderr,
        });
    }
    Ok(!String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

pub fn diff_file_since(
    repo_root: &Path,
    old_commit: &str,
    rel_posix_path: &str,
    include_worktree: bool,
) -> Result<String> {
    let output = if include_worktree {
        run_git(repo_root, &["diff", old_commit, "--", rel_posix_path])?
    } else {
        let range = format!("{old_commit}..HEAD");
        run_git(repo_root, &["diff", &range, "--", rel_posix_path])?
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(EdmError::GitCommand {
            args: format!("diff {old_commit} -- {rel_posix_path}"),
            message: stderr,
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn short_hash(full: &str) -> &str {
    let len = full.len().min(12);
    &full[..len]
}

pub fn strip_win_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        path.to_path_buf()
    }
}

pub fn repo_relative_posix(repo_root: &Path, target_file: &Path) -> Result<String> {
    let canon_root =
        strip_win_verbatim_prefix(&std::fs::canonicalize(repo_root).map_err(|source| {
            EdmError::Io {
                path: repo_root.to_path_buf(),
                source,
            }
        })?);
    let canon_file =
        strip_win_verbatim_prefix(&std::fs::canonicalize(target_file).map_err(|source| {
            EdmError::Io {
                path: target_file.to_path_buf(),
                source,
            }
        })?);

    let rel = canon_file
        .strip_prefix(&canon_root)
        .map_err(|_| EdmError::PathOutsideRepo {
            path: target_file.display().to_string(),
        })?;

    Ok(crate::walker::to_posix_string(rel))
}
