use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::anchor;
use crate::error::{EdmError, Result};
use crate::git;
use crate::markdown::{
    has_windows_drive_prefix, is_external_or_anchor_link, parse_markdown, MarkdownLink,
};
use crate::model::{CheckReport, Diagnostic, RuleId, ScanMode, Severity};
use crate::walker::{to_posix_string, walk_workspace};

/// Standard uppercase repository-root community/legal Markdown files exempted from
/// lowercase kebab-case topic document naming in `source` mode.
/// Directory index `README.md` is handled separately and permitted in any directory.
const STANDARD_ROOT_DOCS: &[&str] = &[
    "CHANGELOG.md",
    "LICENSE.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "CODE_OF_CONDUCT.md",
];

pub struct CheckOptions {
    pub root: PathBuf,
    pub mode: Option<ScanMode>,
    pub strict: bool,
    pub max_depth: Option<usize>,
    pub ignore_patterns: Vec<String>,
}

pub fn resolve_max_depth(mode: ScanMode, explicit: Option<usize>) -> Option<usize> {
    match explicit {
        Some(0) => None,
        Some(limit) => Some(limit),
        None => match mode {
            ScanMode::Source => Some(1),
            ScanMode::Management => None,
        },
    }
}

pub fn detect_scan_mode(root: &Path, explicit: Option<ScanMode>) -> ScanMode {
    if let Some(m) = explicit {
        return m;
    }
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let name = canonical
        .file_name()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name == "management" {
        ScanMode::Management
    } else {
        ScanMode::Source
    }
}

pub fn run_check(opts: &CheckOptions) -> Result<CheckReport> {
    let mode = detect_scan_mode(&opts.root, opts.mode);
    let walk = walk_workspace(&opts.root, &opts.ignore_patterns)?;
    let git_root = git::find_repo_root(&opts.root)?;

    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut checked_anchors = 0usize;

    // 1. AI pollution check (source mode only)
    if mode == ScanMode::Source {
        collect_ai_pollution_diagnostics(&walk.ai_pollution_files, &mut diagnostics);
    }

    // Build lookup map of discovered markdown docs (lowercase posix -> canonical posix)
    let (doc_lookup, all_doc_keys) = index_markdown_docs(&walk.markdown_files);

    // 2. Check root README.md presence (exact uppercase filename)
    let has_exact_root_readme = all_doc_keys.iter().any(|p| p == "README.md");
    if !all_doc_keys.is_empty() && !has_exact_root_readme {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::MissingRootReadme,
            file: "README.md".to_string(),
            line: None,
            message: "root entry 'README.md' (uppercase) is missing".to_string(),
            target: None,
        });
    }

    // 3. Per-document checks & reachability graph construction
    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    let inspect_ctx = DocInspectContext {
        root: &opts.root,
        mode,
        git_root: git_root.as_deref(),
        doc_lookup: &doc_lookup,
    };
    for rel_path in &walk.markdown_files {
        checked_anchors +=
            inspect_markdown_doc(&inspect_ctx, rel_path, &mut graph, &mut diagnostics)?;
    }

    // 4. Shortest-hop BFS from root README.md for orphan & max-depth checks
    let effective_max_depth = resolve_max_depth(mode, opts.max_depth);
    let distances = compute_doc_distances(has_exact_root_readme, &graph);
    collect_reachability_diagnostics(
        mode,
        has_exact_root_readme,
        effective_max_depth,
        &all_doc_keys,
        &distances,
        &mut diagnostics,
    );

    let root_display = opts.root.display().to_string();
    Ok(CheckReport::new(
        root_display,
        mode,
        opts.strict,
        effective_max_depth,
        all_doc_keys.len(),
        checked_anchors,
        diagnostics,
    ))
}

struct DocInspectContext<'a> {
    root: &'a Path,
    mode: ScanMode,
    git_root: Option<&'a Path>,
    doc_lookup: &'a HashMap<String, String>,
}

fn collect_ai_pollution_diagnostics(polluted_files: &[PathBuf], diagnostics: &mut Vec<Diagnostic>) {
    for polluted in polluted_files {
        let rel_str = to_posix_string(polluted);
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::AiPollution,
            file: rel_str.clone(),
            line: None,
            message: format!(
                "AI tool instruction file '{rel_str}' is forbidden in source repository"
            ),
            target: Some(rel_str),
        });
    }
}

fn index_markdown_docs(markdown_files: &[PathBuf]) -> (HashMap<String, String>, Vec<String>) {
    let mut doc_lookup: HashMap<String, String> = HashMap::new();
    let mut all_doc_keys: Vec<String> = Vec::with_capacity(markdown_files.len());
    for rel in markdown_files {
        let posix = to_posix_string(rel);
        doc_lookup.insert(posix.to_ascii_lowercase(), posix.clone());
        all_doc_keys.push(posix);
    }
    (doc_lookup, all_doc_keys)
}

fn inspect_markdown_doc(
    ctx: &DocInspectContext<'_>,
    rel_path: &Path,
    graph: &mut HashMap<String, Vec<String>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<usize> {
    let doc_posix = to_posix_string(rel_path);
    let full_path = ctx.root.join(rel_path);

    if let Some(fname) = rel_path.file_name().map(|s| s.to_string_lossy()) {
        if let Some(diag) = check_doc_filename(ctx.mode, &doc_posix, &fname) {
            diagnostics.push(diag);
        }
    }

    let content = fs::read_to_string(&full_path).map_err(|source| EdmError::Io {
        path: full_path.clone(),
        source,
    })?;
    let parsed = parse_markdown(&content);

    let checked_anchors =
        anchor::check_doc_anchors(&doc_posix, &parsed.anchors, ctx.git_root, diagnostics)?;

    let doc_parent = rel_path.parent().unwrap_or(Path::new(""));
    for link in &parsed.links {
        if let Some(target_doc) =
            check_markdown_link(ctx, &doc_posix, doc_parent, link, diagnostics)
        {
            graph.entry(doc_posix.clone()).or_default().push(target_doc);
        }
    }

    Ok(checked_anchors)
}

fn check_markdown_link(
    ctx: &DocInspectContext<'_>,
    doc_posix: &str,
    doc_parent: &Path,
    link: &MarkdownLink,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<String> {
    if is_external_or_anchor_link(&link.target) {
        return None;
    }

    let raw_target = strip_fragment_and_query(&link.target);
    if raw_target.is_empty() {
        return None;
    }
    let decoded = decode_percent_spaces(&raw_target);

    if decoded.starts_with('/') || decoded.starts_with('\\') || has_windows_drive_prefix(&decoded) {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::InvalidPath,
            file: doc_posix.to_string(),
            line: Some(link.line),
            message: format!("link must use a relative path, not '{decoded}'"),
            target: Some(link.target.clone()),
        });
        return None;
    }

    if contains_segment_ci(&decoded, ".dev-management") {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::InvalidPath,
            file: doc_posix.to_string(),
            line: Some(link.line),
            message: "link references deprecated directory '.dev-management'".to_string(),
            target: Some(link.target.clone()),
        });
        return None;
    }

    let normalized = normalize_relative(doc_parent, &decoded);
    if ctx.mode == ScanMode::Source
        && (normalized.escaped_root || contains_segment_ci(&decoded, "management"))
    {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::BoundaryViolation,
            file: doc_posix.to_string(),
            line: Some(link.line),
            message: format!(
                "source repository link must not escape repo or reference 'management': '{decoded}'"
            ),
            target: Some(link.target.clone()),
        });
        return None;
    }

    let resolved_fs_path = resolve_on_disk(ctx.root, doc_parent, &decoded);
    if !resolved_fs_path.exists() {
        diagnostics.push(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::DeadLink,
            file: doc_posix.to_string(),
            line: Some(link.line),
            message: format!("broken link target does not exist: '{decoded}'"),
            target: Some(link.target.clone()),
        });
        return None;
    }

    if normalized.escaped_root || link.is_image {
        return None;
    }

    let candidate_posix = resolve_doc_candidate(normalized.posix, resolved_fs_path.is_dir());
    ctx.doc_lookup
        .get(&candidate_posix.to_ascii_lowercase())
        .cloned()
}

fn resolve_doc_candidate(posix: String, is_dir: bool) -> String {
    if !is_dir {
        return posix;
    }
    if posix.is_empty() {
        "README.md".to_string()
    } else {
        format!("{posix}/README.md")
    }
}

fn compute_doc_distances(
    has_exact_root_readme: bool,
    graph: &HashMap<String, Vec<String>>,
) -> HashMap<String, usize> {
    let mut distances: HashMap<String, usize> = HashMap::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    if has_exact_root_readme {
        distances.insert("README.md".to_string(), 0);
        queue.push_back("README.md".to_string());
    }

    while let Some(curr) = queue.pop_front() {
        let curr_dist = distances[&curr];
        if let Some(neighbors) = graph.get(&curr) {
            for next in neighbors {
                if !distances.contains_key(next) {
                    distances.insert(next.clone(), curr_dist + 1);
                    queue.push_back(next.clone());
                }
            }
        }
    }
    distances
}

fn collect_reachability_diagnostics(
    mode: ScanMode,
    has_exact_root_readme: bool,
    effective_max_depth: Option<usize>,
    all_doc_keys: &[String],
    distances: &HashMap<String, usize>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for doc_posix in all_doc_keys {
        // Exempt standard root CHANGELOG.md and management process areas.
        if doc_posix.eq_ignore_ascii_case("CHANGELOG.md")
            || is_management_process_doc(mode, doc_posix)
        {
            continue;
        }

        match distances.get(doc_posix) {
            Some(&dist) => {
                if let Some(limit) = effective_max_depth {
                    if dist > limit {
                        let guidance = if limit == 1 {
                            "link it directly in root README.md".to_string()
                        } else {
                            format!(
                                "shorten its link chain from root README.md to at most {limit} hops"
                            )
                        };
                        diagnostics.push(Diagnostic {
                            severity: Severity::Error,
                            rule: RuleId::DepthExceeded,
                            file: doc_posix.clone(),
                            line: None,
                            message: format!(
                                "document '{doc_posix}' is {dist} hops from root README.md (exceeds max depth {limit}); {guidance}"
                            ),
                            target: None,
                        });
                    }
                }
            }
            None => {
                // Avoid duplicate orphan noise when root README.md was misnamed readme.md / index.md.
                if !has_exact_root_readme
                    && (doc_posix.eq_ignore_ascii_case("readme.md")
                        || doc_posix.eq_ignore_ascii_case("index.md"))
                {
                    continue;
                }
                diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    rule: RuleId::OrphanDoc,
                    file: doc_posix.clone(),
                    line: None,
                    message: format!(
                        "document '{doc_posix}' is unreachable from root README.md (orphan doc)"
                    ),
                    target: None,
                });
            }
        }
    }
}

pub(crate) fn is_valid_kebab_case_md(file_name: &str) -> bool {
    let Some(stem) = file_name.strip_suffix(".md") else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    stem.split('-').all(|seg| {
        !seg.is_empty()
            && seg
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

fn is_standard_root_doc(doc_posix: &str) -> bool {
    STANDARD_ROOT_DOCS.contains(&doc_posix)
}

fn check_doc_filename(mode: ScanMode, doc_posix: &str, file_name: &str) -> Option<Diagnostic> {
    if is_management_process_doc(mode, doc_posix) {
        return None;
    }

    if file_name.eq_ignore_ascii_case("readme.md") {
        if file_name != "README.md" {
            return Some(Diagnostic {
                severity: Severity::Error,
                rule: RuleId::InvalidIndexName,
                file: doc_posix.to_string(),
                line: None,
                message: format!("directory index '{file_name}' must be uppercase 'README.md'"),
                target: Some(doc_posix.to_string()),
            });
        }
        return None;
    }

    if file_name.eq_ignore_ascii_case("index.md") {
        return Some(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::InvalidIndexName,
            file: doc_posix.to_string(),
            line: None,
            message: "directory index must be named 'README.md', not 'index.md'".to_string(),
            target: Some(doc_posix.to_string()),
        });
    }

    if mode == ScanMode::Source
        && !is_standard_root_doc(doc_posix)
        && !is_valid_kebab_case_md(file_name)
    {
        return Some(Diagnostic {
            severity: Severity::Error,
            rule: RuleId::InvalidDocName,
            file: doc_posix.to_string(),
            line: None,
            message: format!(
                "topic document '{file_name}' must use lowercase kebab-case naming (matching ^[a-z0-9]+(?:-[a-z0-9]+)*\\.md$, e.g. 'usage-guide.md'); rename the file and update referencing links"
            ),
            target: Some(doc_posix.to_string()),
        });
    }

    None
}

pub(crate) fn is_management_process_doc(mode: ScanMode, doc_posix: &str) -> bool {
    if mode != ScanMode::Management {
        return false;
    }
    let lower = doc_posix.to_ascii_lowercase();
    lower.starts_with("tasks/") || lower.starts_with("archive/")
}

pub(crate) fn strip_fragment_and_query(target: &str) -> String {
    let s = target.trim();
    let end = s.find(['#', '?']).unwrap_or(s.len());
    s[..end].trim().to_string()
}

pub(crate) fn decode_percent_spaces(s: &str) -> String {
    s.replace("%20", " ")
}

fn contains_segment_ci(raw: &str, needle: &str) -> bool {
    raw.replace('\\', "/")
        .split('/')
        .any(|seg| seg.eq_ignore_ascii_case(needle))
}

pub(crate) struct NormalizedRel {
    pub posix: String,
    pub escaped_root: bool,
}

pub(crate) fn normalize_relative(doc_parent: &Path, target: &str) -> NormalizedRel {
    let mut stack: Vec<String> = Vec::new();
    for comp in doc_parent.components() {
        if let Component::Normal(s) = comp {
            stack.push(s.to_string_lossy().into_owned());
        }
    }

    let mut escaped_root = false;
    for seg in target.replace('\\', "/").split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if stack.pop().is_none() {
                    escaped_root = true;
                }
            }
            other => stack.push(other.to_string()),
        }
    }

    NormalizedRel {
        posix: stack.join("/"),
        escaped_root,
    }
}

pub(crate) fn resolve_on_disk(root: &Path, doc_parent: &Path, target: &str) -> PathBuf {
    let mut path = root.join(doc_parent);
    for seg in target.replace('\\', "/").split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                path.pop();
            }
            other => path.push(other),
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kebab_case_md_predicate_matches_exact_grammar() {
        for valid in [
            "a.md",
            "0.md",
            "usage.md",
            "sidecar-architecture.md",
            "v5-guide.md",
            "2026-q4-release-notes.md",
        ] {
            assert!(
                is_valid_kebab_case_md(valid),
                "expected valid kebab-case: {valid}"
            );
        }

        for invalid in [
            "",
            ".md",
            "-.md",
            "MyGuide.md",
            "my_guide.md",
            "my guide.md",
            "使用指南.md",
            "foo--bar.md",
            "-foo.md",
            "foo-.md",
            "foo.bar.md",
            "usage.MD",
            "usage.Md",
            "usage.txt",
            "README.md",
        ] {
            assert!(
                !is_valid_kebab_case_md(invalid),
                "expected invalid kebab-case: {invalid}"
            );
        }
    }

    #[test]
    fn check_doc_filename_enforces_source_and_management_contracts() {
        // Directory index README.md allowed anywhere
        assert!(check_doc_filename(ScanMode::Source, "README.md", "README.md").is_none());
        assert!(check_doc_filename(ScanMode::Source, "docs/README.md", "README.md").is_none());

        // Misnamed index files emit InvalidIndexName (never InvalidDocName)
        let bad_readme = check_doc_filename(ScanMode::Source, "docs/README.MD", "README.MD")
            .expect("expected diagnostic");
        assert_eq!(bad_readme.rule, RuleId::InvalidIndexName);

        let bad_index = check_doc_filename(ScanMode::Source, "docs/INDEX.md", "INDEX.md")
            .expect("expected diagnostic");
        assert_eq!(bad_index.rule, RuleId::InvalidIndexName);

        // Standard uppercase root community/legal docs are exempt only at repo root
        for root_doc in STANDARD_ROOT_DOCS {
            assert!(
                check_doc_filename(ScanMode::Source, root_doc, root_doc).is_none(),
                "expected root exemption for {root_doc}"
            );
            let nested = format!("docs/{root_doc}");
            let diag = check_doc_filename(ScanMode::Source, &nested, root_doc)
                .expect("nested uppercase standard file must fail in source mode");
            assert_eq!(diag.rule, RuleId::InvalidDocName);
        }

        // Management mode permits Chinese & mixed topic names, still rejects bad index names outside tasks/archive
        assert!(
            check_doc_filename(ScanMode::Management, "docs/使用指南.md", "使用指南.md").is_none()
        );
        assert!(
            check_doc_filename(ScanMode::Management, "Constitution.md", "Constitution.md")
                .is_none()
        );
        let mgmt_bad_idx = check_doc_filename(ScanMode::Management, "docs/readme.md", "readme.md")
            .expect("management mode must still enforce README.md casing");
        assert_eq!(mgmt_bad_idx.rule, RuleId::InvalidIndexName);
        assert!(
            check_doc_filename(ScanMode::Management, "tasks/001/index.md", "index.md").is_none()
        );
    }
}
