use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{EdmError, Result};
use crate::git;
use crate::markdown::{
    has_windows_drive_prefix, is_external_or_anchor_link, parse_markdown, MarkdownLink,
    ParsedAnchor,
};
use crate::model::ScanMode;
use crate::rules::{
    decode_percent_spaces, detect_scan_mode, is_management_process_doc, normalize_relative,
    resolve_on_disk, strip_fragment_and_query,
};
use crate::walker::{to_posix_string, walk_workspace};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeView {
    Dir,
    Links,
}

pub struct TreeOptions {
    pub root: PathBuf,
    pub mode: Option<ScanMode>,
    pub level: u8,
    pub by_links: bool,
    pub resolve_anchors: bool,
    pub ignore_patterns: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AnchorState {
    Ok,
    Stale,
    Dirty,
    StaleAndDirty,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeAnchorInfo {
    pub line: usize,
    pub target_file: String,
    pub anchored_commit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_commit: Option<String>,
    pub state: AnchorState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocMeta {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<String>,
    pub orphan: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<TreeAnchorInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TreeNode {
    Dir {
        name: String,
        path: String,
        children: Vec<TreeNode>,
    },
    Doc {
        name: String,
        #[serde(flatten)]
        meta: DocMeta,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        children: Vec<TreeNode>,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeSummary {
    pub docs: usize,
    pub linked: usize,
    pub orphans: usize,
    pub anchors: usize,
    pub stale: usize,
    pub dirty: usize,
    pub anchor_errors: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct TreeReport {
    pub root: String,
    pub root_name: String,
    pub mode: ScanMode,
    pub view: TreeView,
    pub level: u8,
    pub summary: TreeSummary,
    pub tree: Vec<TreeNode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub orphans: Vec<DocMeta>,
}

pub fn build_tree(opts: &TreeOptions) -> Result<TreeReport> {
    let mode = detect_scan_mode(&opts.root, opts.mode);
    let walk = walk_workspace(&opts.root, &opts.ignore_patterns)?;
    let git_root = if opts.resolve_anchors {
        git::find_repo_root(&opts.root)?
    } else {
        None
    };

    let mut doc_lookup: HashMap<String, String> = HashMap::new();
    let mut all_doc_keys: Vec<String> = Vec::with_capacity(walk.markdown_files.len());
    for rel in &walk.markdown_files {
        let posix = to_posix_string(rel);
        doc_lookup.insert(posix.to_ascii_lowercase(), posix.clone());
        all_doc_keys.push(posix);
    }

    let has_exact_root_readme = all_doc_keys.iter().any(|p| p == "README.md");
    let mut graph: HashMap<String, Vec<String>> = HashMap::new();
    let mut metas: HashMap<String, DocMeta> = HashMap::new();

    for rel_path in &walk.markdown_files {
        let doc_posix = to_posix_string(rel_path);
        let full_path = opts.root.join(rel_path);
        let content = fs::read_to_string(&full_path).map_err(|source| EdmError::Io {
            path: full_path.clone(),
            source,
        })?;
        let parsed = parse_markdown(&content);

        let doc_parent = rel_path.parent().unwrap_or(Path::new(""));
        let edges = collect_internal_link_edges(
            &opts.root,
            &doc_posix,
            doc_parent,
            &parsed.links,
            &doc_lookup,
        );
        if !edges.is_empty() {
            graph.insert(doc_posix.clone(), edges);
        }

        let anchor_infos =
            collect_doc_anchors(&parsed.anchors, opts.resolve_anchors, git_root.as_deref())?;

        metas.insert(
            doc_posix.clone(),
            DocMeta {
                path: doc_posix,
                title: parsed.title,
                summary: parsed.summary,
                headings: parsed.headings,
                orphan: false,
                anchors: anchor_infos,
            },
        );
    }

    let visited = compute_reachable_docs(has_exact_root_readme, &graph);
    let summary = summarize_docs_and_mark_orphans(mode, &all_doc_keys, &visited, &mut metas);

    let view = if opts.by_links {
        TreeView::Links
    } else {
        TreeView::Dir
    };

    let (tree, orphans) = match view {
        TreeView::Dir => (build_dir_tree(&all_doc_keys, &metas), Vec::new()),
        TreeView::Links => build_link_tree(&all_doc_keys, has_exact_root_readme, &graph, &metas),
    };

    let canon = fs::canonicalize(&opts.root).unwrap_or_else(|_| opts.root.clone());
    let root_name = canon
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| opts.root.display().to_string());

    Ok(TreeReport {
        root: opts.root.display().to_string(),
        root_name,
        mode,
        view,
        level: opts.level,
        summary,
        tree,
        orphans,
    })
}

fn collect_internal_link_edges(
    root: &Path,
    doc_posix: &str,
    doc_parent: &Path,
    links: &[MarkdownLink],
    doc_lookup: &HashMap<String, String>,
) -> Vec<String> {
    let mut edges = Vec::new();
    let mut seen_targets: HashSet<String> = HashSet::new();

    for link in links {
        if link.is_image || is_external_or_anchor_link(&link.target) {
            continue;
        }
        let raw_target = strip_fragment_and_query(&link.target);
        if raw_target.is_empty() {
            continue;
        }
        let decoded = decode_percent_spaces(&raw_target);
        if decoded.starts_with('/')
            || decoded.starts_with('\\')
            || has_windows_drive_prefix(&decoded)
        {
            continue;
        }
        let normalized = normalize_relative(doc_parent, &decoded);
        if normalized.escaped_root {
            continue;
        }
        let resolved_fs = resolve_on_disk(root, doc_parent, &decoded);
        if !resolved_fs.exists() {
            continue;
        }
        let candidate = if !resolved_fs.is_dir() {
            normalized.posix
        } else if normalized.posix.is_empty() {
            "README.md".to_string()
        } else {
            format!("{}/README.md", normalized.posix)
        };
        if let Some(canonical_target) = doc_lookup.get(&candidate.to_ascii_lowercase()) {
            if canonical_target != doc_posix && seen_targets.insert(canonical_target.clone()) {
                edges.push(canonical_target.clone());
            }
        }
    }

    edges
}

fn collect_doc_anchors(
    anchors: &[ParsedAnchor],
    resolve_anchors: bool,
    git_root: Option<&Path>,
) -> Result<Vec<TreeAnchorInfo>> {
    let mut anchor_infos = Vec::with_capacity(anchors.len());
    if resolve_anchors {
        for anchor in anchors {
            anchor_infos.push(evaluate_anchor(anchor, git_root)?);
        }
        return Ok(anchor_infos);
    }

    for anchor in anchors {
        anchor_infos.push(match anchor {
            ParsedAnchor::Valid { line, path, commit } => TreeAnchorInfo {
                line: *line,
                target_file: path.clone(),
                anchored_commit: commit.clone(),
                latest_commit: None,
                state: AnchorState::Ok,
                detail: None,
            },
            ParsedAnchor::Invalid { line, raw, reason } => TreeAnchorInfo {
                line: *line,
                target_file: raw.clone(),
                anchored_commit: String::new(),
                latest_commit: None,
                state: AnchorState::Error,
                detail: Some(reason.clone()),
            },
        });
    }
    Ok(anchor_infos)
}

fn compute_reachable_docs(
    has_exact_root_readme: bool,
    graph: &HashMap<String, Vec<String>>,
) -> HashSet<String> {
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    if has_exact_root_readme {
        visited.insert("README.md".to_string());
        queue.push_back("README.md".to_string());
    }
    while let Some(curr) = queue.pop_front() {
        if let Some(neighbors) = graph.get(&curr) {
            for next in neighbors {
                if visited.insert(next.clone()) {
                    queue.push_back(next.clone());
                }
            }
        }
    }
    visited
}

fn summarize_docs_and_mark_orphans(
    mode: ScanMode,
    all_doc_keys: &[String],
    visited: &HashSet<String>,
    metas: &mut HashMap<String, DocMeta>,
) -> TreeSummary {
    let mut summary = TreeSummary {
        docs: all_doc_keys.len(),
        linked: 0,
        orphans: 0,
        anchors: 0,
        stale: 0,
        dirty: 0,
        anchor_errors: 0,
    };

    for key in all_doc_keys {
        let is_reachable = visited.contains(key);
        let is_exempt =
            key.eq_ignore_ascii_case("CHANGELOG.md") || is_management_process_doc(mode, key);
        let is_orphan = !is_reachable && !is_exempt;

        if is_reachable {
            summary.linked += 1;
        }
        if is_orphan {
            summary.orphans += 1;
        }

        if let Some(meta) = metas.get_mut(key) {
            meta.orphan = is_orphan;
            for a in &meta.anchors {
                summary.anchors += 1;
                match a.state {
                    AnchorState::Ok => {}
                    AnchorState::Stale => summary.stale += 1,
                    AnchorState::Dirty => summary.dirty += 1,
                    AnchorState::StaleAndDirty => {
                        summary.stale += 1;
                        summary.dirty += 1;
                    }
                    AnchorState::Error => summary.anchor_errors += 1,
                }
            }
        }
    }

    summary
}

fn evaluate_anchor(anchor: &ParsedAnchor, git_root: Option<&Path>) -> Result<TreeAnchorInfo> {
    match anchor {
        ParsedAnchor::Invalid { line, raw, reason } => Ok(TreeAnchorInfo {
            line: *line,
            target_file: raw.clone(),
            anchored_commit: String::new(),
            latest_commit: None,
            state: AnchorState::Error,
            detail: Some(reason.clone()),
        }),
        ParsedAnchor::Valid { line, path, commit } => {
            let Some(repo_root) = git_root else {
                return Ok(TreeAnchorInfo {
                    line: *line,
                    target_file: path.clone(),
                    anchored_commit: commit.clone(),
                    latest_commit: None,
                    state: AnchorState::Error,
                    detail: Some("not in a git repository".to_string()),
                });
            };
            if !repo_root.join(path).is_file() {
                return Ok(TreeAnchorInfo {
                    line: *line,
                    target_file: path.clone(),
                    anchored_commit: commit.clone(),
                    latest_commit: None,
                    state: AnchorState::Error,
                    detail: Some("file missing".to_string()),
                });
            }
            let Some(resolved_full) = git::resolve_commit(repo_root, commit)? else {
                return Ok(TreeAnchorInfo {
                    line: *line,
                    target_file: path.clone(),
                    anchored_commit: commit.clone(),
                    latest_commit: None,
                    state: AnchorState::Error,
                    detail: Some("unknown commit".to_string()),
                });
            };
            let latest = git::latest_commit_for_file(repo_root, path)?;
            let dirty = git::is_file_dirty(repo_root, path)?;
            let is_stale = latest
                .as_deref()
                .map(|l| l != resolved_full.as_str())
                .unwrap_or(false);
            let latest_short = latest.as_deref().map(|h| git::short_hash(h).to_string());
            let state = match (is_stale, dirty) {
                (false, false) => AnchorState::Ok,
                (true, false) => AnchorState::Stale,
                (false, true) => AnchorState::Dirty,
                (true, true) => AnchorState::StaleAndDirty,
            };
            Ok(TreeAnchorInfo {
                line: *line,
                target_file: path.clone(),
                anchored_commit: git::short_hash(&resolved_full).to_string(),
                latest_commit: latest_short,
                state,
                detail: None,
            })
        }
    }
}

#[derive(Default)]
struct DirBuilder {
    files: Vec<String>,
    subdirs: BTreeMap<String, DirBuilder>,
}

impl DirBuilder {
    fn insert(&mut self, segments: &[&str], full_posix: &str) {
        if segments.len() == 1 {
            self.files.push(full_posix.to_string());
            return;
        }
        let child = self.subdirs.entry(segments[0].to_string()).or_default();
        child.insert(&segments[1..], full_posix);
    }

    fn into_nodes(mut self, prefix: &str, metas: &HashMap<String, DocMeta>) -> Vec<TreeNode> {
        // Put README.md first inside every directory, then other .md files alphabetically.
        self.files.sort_by(|a, b| {
            let name_a = a.rsplit('/').next().unwrap_or(a);
            let name_b = b.rsplit('/').next().unwrap_or(b);
            let rank_a = if name_a.eq_ignore_ascii_case("readme.md") {
                0
            } else {
                1
            };
            let rank_b = if name_b.eq_ignore_ascii_case("readme.md") {
                0
            } else {
                1
            };
            (rank_a, name_a.to_ascii_lowercase(), a).cmp(&(rank_b, name_b.to_ascii_lowercase(), b))
        });

        let mut nodes = Vec::new();
        for full_posix in self.files {
            if let Some(meta) = metas.get(&full_posix) {
                let name = full_posix
                    .rsplit('/')
                    .next()
                    .unwrap_or(&full_posix)
                    .to_string();
                nodes.push(TreeNode::Doc {
                    name,
                    meta: meta.clone(),
                    children: Vec::new(),
                });
            }
        }

        for (dir_name, sub) in self.subdirs {
            let dir_path = if prefix.is_empty() {
                dir_name.clone()
            } else {
                format!("{prefix}/{dir_name}")
            };
            let children = sub.into_nodes(&dir_path, metas);
            nodes.push(TreeNode::Dir {
                name: dir_name,
                path: dir_path,
                children,
            });
        }

        nodes
    }
}

fn build_dir_tree(all_doc_keys: &[String], metas: &HashMap<String, DocMeta>) -> Vec<TreeNode> {
    let mut root = DirBuilder::default();
    for key in all_doc_keys {
        let segs: Vec<&str> = key.split('/').collect();
        if !segs.is_empty() {
            root.insert(&segs, key);
        }
    }
    root.into_nodes("", metas)
}

fn build_link_tree(
    all_doc_keys: &[String],
    has_root_readme: bool,
    graph: &HashMap<String, Vec<String>>,
    metas: &HashMap<String, DocMeta>,
) -> (Vec<TreeNode>, Vec<DocMeta>) {
    let mut visited: HashSet<String> = HashSet::new();
    let mut tree = Vec::new();

    if has_root_readme {
        if let Some(root_node) = build_link_dfs("README.md", graph, metas, &mut visited) {
            tree.push(root_node);
        }
    }

    let mut orphans = Vec::new();
    for key in all_doc_keys {
        if !visited.contains(key) {
            if let Some(meta) = metas.get(key) {
                if meta.orphan {
                    orphans.push(meta.clone());
                }
            }
        }
    }

    (tree, orphans)
}

fn build_link_dfs(
    key: &str,
    graph: &HashMap<String, Vec<String>>,
    metas: &HashMap<String, DocMeta>,
    visited: &mut HashSet<String>,
) -> Option<TreeNode> {
    if !visited.insert(key.to_string()) {
        return None;
    }
    let meta = metas.get(key)?.clone();
    let mut children = Vec::new();
    if let Some(neighbors) = graph.get(key) {
        for next in neighbors {
            if let Some(child) = build_link_dfs(next, graph, metas, visited) {
                children.push(child);
            }
        }
    }
    Some(TreeNode::Doc {
        name: key.to_string(),
        meta,
        children,
    })
}
