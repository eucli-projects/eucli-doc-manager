use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use tempfile::TempDir;

fn edm_bin() -> &'static str {
    env!("CARGO_BIN_EXE_edm")
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("failed to execute git");
    assert!(
        out.status.success(),
        "git {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn init_git_repo(dir: &Path) {
    git(dir, &["init", "-b", "main"]);
    git(dir, &["config", "user.email", "test@eucli.local"]);
    git(dir, &["config", "user.name", "EDM Test"]);
}

fn write(base: &Path, rel: &str, content: &str) {
    let full = base.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(full, content).unwrap();
}

#[test]
fn clean_source_repo_passes_with_zero_exit_code() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    init_git_repo(root);

    write(root, "src/main.rs", "fn main() {}\n");
    write(
        root,
        "README.md",
        "# Demo\n\n- [Docs](docs/README.md)\n- [Usage](docs/usage.md)\n",
    );
    write(root, "CHANGELOG.md", "# Changelog\n");
    write(
        root,
        "docs/README.md",
        "> Parent: [Root](../README.md)\n\nSee [Usage](usage.md).\n",
    );
    write(
        root,
        "docs/usage.md",
        "> Parent: [Docs](README.md)\n\nUsage text.\n",
    );

    git(root, &["add", "."]);
    git(root, &["commit", "-m", "initial"]);

    // Pin src/main.rs to docs/usage.md
    let pin = Command::new(edm_bin())
        .args(["pin"])
        .arg(root.join("docs/usage.md"))
        .arg(root.join("src/main.rs"))
        .output()
        .unwrap();
    assert_eq!(pin.status.code(), Some(0));

    let out = Command::new(edm_bin())
        .args(["check", "--strict", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["passed"], true);
    assert_eq!(json["summary"]["errors"], 0);
    assert_eq!(json["summary"]["warnings"], 0);
    assert_eq!(json["summary"]["checked_anchors"], 1);
}

#[test]
fn catches_structural_boundary_and_ai_pollution_errors() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(
        root,
        "README.md",
        concat!(
            "# Bad Repo\n",
            "- [Broken](docs/nope.md)\n",
            "- [AbsWin](E:\\secret\\file.md)\n",
            "- [AbsUnix](/docs/usage.md)\n",
            "- [OldDev](.dev-management/Constitution.md)\n",
            "- [Escape](../management/README.md)\n",
            "- [Sub](sub/readme.md)\n",
            "- [Other](other/index.md)\n",
        ),
    );
    write(root, "docs/orphan.md", "# Nobody links me\n");
    write(root, "sub/readme.md", "# Lowercase readme\n");
    write(root, "other/index.md", "# Index md\n");
    write(root, "AGENTS.md", "# Pollution\n");
    write(root, "CLAUDE.md", "# Pollution 2\n");

    let out = Command::new(edm_bin())
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));

    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let diags = json["diagnostics"].as_array().unwrap();
    let rules: Vec<&str> = diags.iter().map(|d| d["rule"].as_str().unwrap()).collect();

    assert!(rules.contains(&"dead-link"), "rules: {rules:?}");
    assert!(rules.contains(&"orphan-doc"), "rules: {rules:?}");
    assert!(rules.contains(&"invalid-index-name"), "rules: {rules:?}");
    assert!(rules.contains(&"invalid-path"), "rules: {rules:?}");
    assert!(rules.contains(&"boundary-violation"), "rules: {rules:?}");
    assert!(
        rules.iter().filter(|&&r| r == "ai-pollution").count() == 2,
        "rules: {rules:?}"
    );
}

#[test]
fn anchor_lifecycle_pin_dirty_stale_diff_and_sync() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    init_git_repo(root);

    write(root, "src/a.rs", "pub fn alpha() -> i32 { 1 }\n");
    write(root, "src/b.rs", "pub fn beta() -> i32 { 2 }\n");
    write(root, "README.md", "# App\n\nSee [Guide](docs/guide.md).\n");
    write(root, "docs/guide.md", "# Guide\n\nUses alpha and beta.\n");

    git(root, &["add", "."]);
    git(root, &["commit", "-m", "v1"]);

    // 1. Pin both files
    let pin = Command::new(edm_bin())
        .args(["pin"])
        .arg(root.join("docs/guide.md"))
        .arg(root.join("src/a.rs"))
        .arg(root.join("src/b.rs"))
        .output()
        .unwrap();
    assert_eq!(pin.status.code(), Some(0));

    // 2. Dirty working tree on src/a.rs -> warning only unless --strict
    write(root, "src/a.rs", "pub fn alpha() -> i32 { 42 }\n");
    let check_dirty = Command::new(edm_bin())
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(check_dirty.status.code(), Some(0));
    let dirty_json: Value = serde_json::from_slice(&check_dirty.stdout).unwrap();
    assert_eq!(dirty_json["summary"]["warnings"], 1);
    assert_eq!(dirty_json["diagnostics"][0]["rule"], "anchor-dirty");

    let check_dirty_strict = Command::new(edm_bin())
        .args(["check", "--strict"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(check_dirty_strict.status.code(), Some(1));

    // 3. Commit src/a.rs -> anchor-stale warning
    git(root, &["add", "src/a.rs"]);
    git(root, &["commit", "-m", "v2 alpha"]);

    let check_stale = Command::new(edm_bin())
        .args(["check", "--strict", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(check_stale.status.code(), Some(1));
    let stale_json: Value = serde_json::from_slice(&check_stale.stdout).unwrap();
    assert_eq!(stale_json["diagnostics"][0]["rule"], "anchor-stale");

    // 4. edm diff shows actual code change for src/a.rs
    let diff_out = Command::new(edm_bin())
        .args(["diff", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(diff_out.status.code(), Some(0));
    let diff_json: Value = serde_json::from_slice(&diff_out.stdout).unwrap();
    let entries = diff_json.as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["target_file"], "src/a.rs");
    assert!(entries[0]["diff"].as_str().unwrap().contains("42"));

    // 5. edm sync --dry-run does not modify file
    let before = fs::read_to_string(root.join("docs/guide.md")).unwrap();
    let dry = Command::new(edm_bin())
        .args(["sync", "--dry-run"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(dry.status.code(), Some(0));
    assert_eq!(
        fs::read_to_string(root.join("docs/guide.md")).unwrap(),
        before
    );

    // 6. edm sync refreshes stale anchor and check --strict passes
    let sync = Command::new(edm_bin())
        .args(["sync"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(sync.status.code(), Some(0));

    let check_after = Command::new(edm_bin())
        .args(["check", "--strict", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(check_after.status.code(), Some(0));
    let after_json: Value = serde_json::from_slice(&check_after.stdout).unwrap();
    assert_eq!(after_json["summary"]["errors"], 0);
    assert_eq!(after_json["summary"]["warnings"], 0);
}

#[test]
fn invalid_anchor_missing_file_and_unknown_commit_fail_check() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    init_git_repo(root);

    write(root, "src/real.rs", "fn main() {}\n");
    write(
        root,
        "README.md",
        concat!(
            "# Demo\n",
            "<!-- edm-dep: missing_at_sign -->\n",
            "<!-- edm-dep: src/ghost.rs @ deadbeef1234 -->\n",
            "<!-- edm-dep: src/real.rs @ deadbeef1234 -->\n",
        ),
    );
    git(root, &["add", "."]);
    git(root, &["commit", "-m", "init"]);

    let out = Command::new(edm_bin())
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let rules: Vec<&str> = json["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["rule"].as_str().unwrap())
        .collect();
    assert!(rules.contains(&"invalid-anchor"), "rules: {rules:?}");
    assert!(rules.contains(&"anchor-missing-file"), "rules: {rules:?}");
    assert!(rules.contains(&"anchor-invalid-commit"), "rules: {rules:?}");
}

#[test]
fn management_mode_allows_sibling_source_links_and_skips_tasks_archive() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path();

    write(ws, "my-app/README.md", "# My App\n");
    write(
        ws,
        "management/README.md",
        "# Mgmt\n- [App](../my-app/README.md)\n- [Rules](Constitution.md)\n",
    );
    write(ws, "management/Constitution.md", "# Rules\n");
    write(ws, "management/tasks/001-demo/spec.md", "# Freeform spec\n");
    write(ws, "management/archive/000-old/index.md", "# Old archive\n");

    let mgmt = ws.join("management");
    let out = Command::new(edm_bin())
        .args(["check", "--strict", "--json"])
        .arg(&mgmt)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["mode"], "management");
    assert_eq!(json["passed"], true);
}

#[test]
fn ignore_flag_and_gitignore_skip_excluded_paths() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(root, ".gitignore", "ignored-dir/\n");
    write(root, "README.md", "# Clean\n");
    write(root, "ignored-dir/orphan.md", "# Ignored by gitignore\n");
    write(root, "third-party/AGENTS.md", "# Ignored by --ignore\n");

    let out = Command::new(edm_bin())
        .args(["check", "--ignore", "third-party", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn tree_command_renders_three_levels_dir_and_links_views() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();
    init_git_repo(root);

    write(root, "src/cli.rs", "pub fn run() {}\n");
    write(
        root,
        "README.md",
        "# Demo Tool\n\nRoot intro sentence.\n\nSee [Docs](docs/README.md).\n",
    );
    write(
        root,
        "docs/README.md",
        "> Parent: [Root](../README.md)\n\n# Docs Index\n\nAll topic docs.\n\nSee [Usage](usage.md).\n",
    );
    write(
        root,
        "docs/usage.md",
        "> Parent: [Docs](README.md)\n\n# Usage Guide\n\nHow to run commands.\n\n## Commands\n\n## Exit Codes\n",
    );
    write(
        root,
        "docs/lonely.md",
        "# Lonely Draft\n\nNobody links here.\n\n## Notes\n",
    );

    git(root, &["add", "."]);
    git(root, &["commit", "-m", "v1"]);

    // Pin src/cli.rs to docs/usage.md, then update src/cli.rs so anchor becomes stale
    let pin = Command::new(edm_bin())
        .args(["pin"])
        .arg(root.join("docs/usage.md"))
        .arg(root.join("src/cli.rs"))
        .output()
        .unwrap();
    assert_eq!(pin.status.code(), Some(0));

    write(root, "src/cli.rs", "pub fn run() { println!(\"v2\"); }\n");
    git(root, &["add", "src/cli.rs"]);
    git(root, &["commit", "-m", "v2"]);

    // Level 1 (default dir view): skeleton with [ORPHAN], no summaries/H2s
    let l1 = Command::new(edm_bin())
        .args(["tree", "-L", "1"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(l1.status.code(), Some(0));
    let l1_text = String::from_utf8_lossy(&l1.stdout);
    assert!(l1_text.contains("README.md"));
    assert!(l1_text.contains("lonely.md [ORPHAN]"));
    assert!(!l1_text.contains("How to run commands."));
    assert!(!l1_text.contains("§§"));

    // Level 2 (default): includes title, summary, and anchor badge
    let l2 = Command::new(edm_bin())
        .args(["tree", "-L", "2"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(l2.status.code(), Some(0));
    let l2_text = String::from_utf8_lossy(&l2.stdout);
    assert!(l2_text.contains("usage.md — Usage Guide [1 dep, 1 stale]"));
    assert!(l2_text.contains("How to run commands."));
    assert!(!l2_text.contains("§§"));

    // Level 3: includes H2 outline and per-anchor status detail
    let l3 = Command::new(edm_bin())
        .args(["tree", "-L", "3"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(l3.status.code(), Some(0));
    let l3_text = String::from_utf8_lossy(&l3.stdout);
    assert!(l3_text.contains("§§ Commands · Exit Codes"));
    assert!(l3_text.contains("@ src/cli.rs @"));
    assert!(l3_text.contains("[STALE]"));

    // --by-links + --json: separates orphan into orphans array
    let links_json_out = Command::new(edm_bin())
        .args(["tree", "--by-links", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(links_json_out.status.code(), Some(0));
    let json: Value = serde_json::from_slice(&links_json_out.stdout).unwrap();
    assert_eq!(json["view"], "links");
    assert_eq!(json["summary"]["docs"], 4);
    assert_eq!(json["summary"]["linked"], 3);
    assert_eq!(json["summary"]["orphans"], 1);
    assert_eq!(json["summary"]["stale"], 1);
    assert_eq!(json["orphans"][0]["path"], "docs/lonely.md");
}

#[test]
fn guide_command_prints_catalog_topics_all_and_rejects_unknown() {
    // 1. Default catalog
    let cat = Command::new(edm_bin()).args(["guide"]).output().unwrap();
    assert_eq!(cat.status.code(), Some(0));
    let cat_text = String::from_utf8_lossy(&cat.stdout);
    assert!(cat_text.contains("edm guide usage"));
    assert!(cat_text.contains("edm guide anchors"));
    assert!(cat_text.contains("edm guide all"));

    // 2. Specific topic strips breadcrumb and prints doc body
    let usage = Command::new(edm_bin())
        .args(["guide", "usage"])
        .output()
        .unwrap();
    assert_eq!(usage.status.code(), Some(0));
    let usage_text = String::from_utf8_lossy(&usage.stdout);
    assert!(usage_text.starts_with("# 使用指南"));
    assert!(!usage_text.contains("> 归属："));
    assert!(usage_text.contains("edm guide"));

    // 3. all + --json
    let all_json = Command::new(edm_bin())
        .args(["guide", "all", "--json"])
        .output()
        .unwrap();
    assert_eq!(all_json.status.code(), Some(0));
    let json: Value = serde_json::from_slice(&all_json.stdout).unwrap();
    assert_eq!(json["topic"], "all");
    let content = json["content"].as_str().unwrap();
    assert!(content.contains("# 使用指南"));
    assert!(content.contains("# 依赖锚点语法"));

    // 4. Unknown topic exits with code 2
    let bad = Command::new(edm_bin())
        .args(["guide", "nonexistent"])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(2));
}

#[test]
fn source_mode_enforces_one_hop_depth_by_default_and_supports_overrides() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(root, "README.md", "# Demo\n\n- [Docs](docs/README.md)\n");
    write(
        root,
        "docs/README.md",
        "> Parent: [Root](../README.md)\n\n- [Usage](usage.md)\n",
    );
    write(
        root,
        "docs/usage.md",
        "> Parent: [Docs](README.md)\n\n- [Deep](deep.md)\n",
    );
    write(root, "docs/deep.md", "# Deep doc\n");
    write(root, "docs/orphan.md", "# Truly orphan\n");

    // 1. Default source mode (max_depth = 1): usage.md (2 hops) and deep.md (3 hops) fail depth-exceeded;
    //    orphan.md fails ONLY orphan-doc (never duplicated as depth-exceeded).
    let default_out = Command::new(edm_bin())
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(default_out.status.code(), Some(1));
    let json: Value = serde_json::from_slice(&default_out.stdout).unwrap();
    assert_eq!(json["max_depth"], 1);
    let diags = json["diagnostics"].as_array().unwrap();
    let pairs: Vec<(&str, &str)> = diags
        .iter()
        .map(|d| (d["file"].as_str().unwrap(), d["rule"].as_str().unwrap()))
        .collect();
    assert!(
        pairs.contains(&("docs/usage.md", "depth-exceeded")),
        "pairs: {pairs:?}"
    );
    assert!(
        pairs.contains(&("docs/deep.md", "depth-exceeded")),
        "pairs: {pairs:?}"
    );
    assert!(
        pairs.contains(&("docs/orphan.md", "orphan-doc")),
        "pairs: {pairs:?}"
    );
    assert!(
        !pairs.contains(&("docs/orphan.md", "depth-exceeded")),
        "orphan must not also report depth-exceeded: {pairs:?}"
    );

    // 2. Remove orphan and test --max-depth 2 (allows usage.md at 2 hops, rejects deep.md at 3 hops)
    fs::remove_file(root.join("docs/orphan.md")).unwrap();
    let depth2_out = Command::new(edm_bin())
        .args(["check", "--max-depth", "2", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(depth2_out.status.code(), Some(1));
    let d2: Value = serde_json::from_slice(&depth2_out.stdout).unwrap();
    assert_eq!(d2["max_depth"], 2);
    let d2_files: Vec<&str> = d2["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["file"].as_str().unwrap())
        .collect();
    assert_eq!(d2_files, vec!["docs/deep.md"]);

    // 3. --max-depth 0 disables hop depth check completely
    let unlimited_out = Command::new(edm_bin())
        .args(["check", "--max-depth", "0", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(unlimited_out.status.code(), Some(0));
    let unlim: Value = serde_json::from_slice(&unlimited_out.stdout).unwrap();
    assert!(unlim.get("max_depth").is_none());
    assert_eq!(unlim["passed"], true);
}

#[test]
fn management_mode_defaults_to_unlimited_hop_depth() {
    let tmp = TempDir::new().unwrap();
    let ws = tmp.path();

    write(
        ws,
        "management/README.md",
        "# Mgmt\n- [Guide](guide/README.md)\n",
    );
    write(
        ws,
        "management/guide/README.md",
        "# Guide\n- [Detail](detail.md)\n",
    );
    write(ws, "management/guide/detail.md", "# Detail\n");

    let mgmt = ws.join("management");
    let out = Command::new(edm_bin())
        .args(["check", "--strict", "--json"])
        .arg(&mgmt)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["mode"], "management");
    assert!(json.get("max_depth").is_none());
    assert_eq!(json["passed"], true);
}

#[test]
fn source_mode_allows_valid_kebab_case_and_standard_root_docs() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(
        root,
        "README.md",
        concat!(
            "# Demo\n\n",
            "- [Docs](docs/README.md)\n",
            "- [Usage](docs/usage.md)\n",
            "- [Sidecar](docs/sidecar-architecture.md)\n",
            "- [V5 Guide](docs/v5-guide.md)\n",
            "- [Notes](docs/2026-q4-notes.md)\n",
            "- [Nested](nested/README.md)\n",
            "- [License](LICENSE.md)\n",
            "- [Contributing](CONTRIBUTING.md)\n",
            "- [Security](SECURITY.md)\n",
            "- [Code of Conduct](CODE_OF_CONDUCT.md)\n",
        ),
    );
    write(root, "CHANGELOG.md", "# Changelog\n");
    write(root, "LICENSE.md", "# License\n");
    write(root, "CONTRIBUTING.md", "# Contributing\n");
    write(root, "SECURITY.md", "# Security\n");
    write(root, "CODE_OF_CONDUCT.md", "# Code of Conduct\n");
    write(root, "docs/README.md", "# Docs\n");
    write(root, "docs/usage.md", "# Usage\n");
    write(root, "docs/sidecar-architecture.md", "# Sidecar\n");
    write(root, "docs/v5-guide.md", "# V5 Guide\n");
    write(root, "docs/2026-q4-notes.md", "# Notes\n");
    write(root, "nested/README.md", "# Nested\n");

    let out = Command::new(edm_bin())
        .args(["check", "--mode", "source", "--strict", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["passed"], true);
    assert_eq!(json["summary"]["errors"], 0);
    assert_eq!(json["summary"]["warnings"], 0);
}

#[test]
fn source_mode_rejects_non_kebab_case_topic_filenames() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(
        root,
        "README.md",
        concat!(
            "# Demo\n\n",
            "- [Valid](docs/valid-doc.md)\n",
            "- [Upper](docs/MyGuide.md)\n",
            "- [Underscore](docs/my_guide.md)\n",
            "- [Space](docs/my%20guide.md)\n",
            "- [Chinese](docs/使用指南.md)\n",
            "- [DoubleHyphen](docs/foo--bar.md)\n",
            "- [LeadingHyphen](docs/-foo.md)\n",
            "- [TrailingHyphen](docs/foo-.md)\n",
            "- [UpperExt](docs/usage.MD)\n",
            "- [DotInStem](docs/foo.bar.md)\n",
            "- [NonRootStandard](docs/SECURITY.md)\n",
            "- [WrongCaseChangelog](Changelog.md)\n",
            "- [BadReadme](sub/readme.md)\n",
            "- [BadIndex](other/index.md)\n",
        ),
    );
    write(root, "docs/valid-doc.md", "# Valid\n");
    write(root, "docs/MyGuide.md", "# Upper\n");
    write(root, "docs/my_guide.md", "# Underscore\n");
    write(root, "docs/my guide.md", "# Space\n");
    write(root, "docs/使用指南.md", "# Chinese\n");
    write(root, "docs/foo--bar.md", "# Double hyphen\n");
    write(root, "docs/-foo.md", "# Leading hyphen\n");
    write(root, "docs/foo-.md", "# Trailing hyphen\n");
    write(root, "docs/usage.MD", "# Upper ext\n");
    write(root, "docs/foo.bar.md", "# Dot in stem\n");
    write(root, "docs/SECURITY.md", "# Non-root standard file\n");
    write(root, "Changelog.md", "# Wrong case changelog\n");
    write(root, "sub/readme.md", "# Lowercase readme\n");
    write(root, "other/index.md", "# Index md\n");

    let out = Command::new(edm_bin())
        .args(["check", "--mode", "source", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));

    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    let diags = json["diagnostics"].as_array().unwrap();
    let pairs: Vec<(&str, &str)> = diags
        .iter()
        .map(|d| (d["file"].as_str().unwrap(), d["rule"].as_str().unwrap()))
        .collect();

    let expected_invalid_docs = [
        "Changelog.md",
        "docs/-foo.md",
        "docs/MyGuide.md",
        "docs/SECURITY.md",
        "docs/foo--bar.md",
        "docs/foo-.md",
        "docs/foo.bar.md",
        "docs/my guide.md",
        "docs/my_guide.md",
        "docs/usage.MD",
        "docs/使用指南.md",
    ];
    for file in expected_invalid_docs {
        assert!(
            pairs.contains(&(file, "invalid-doc-name")),
            "expected invalid-doc-name for {file}; got pairs: {pairs:?}"
        );
    }

    // Index naming violations must emit only invalid-index-name (no duplicate invalid-doc-name).
    assert!(pairs.contains(&("sub/readme.md", "invalid-index-name")));
    assert!(!pairs.contains(&("sub/readme.md", "invalid-doc-name")));
    assert!(pairs.contains(&("other/index.md", "invalid-index-name")));
    assert!(!pairs.contains(&("other/index.md", "invalid-doc-name")));

    // Valid kebab-case doc must not trigger any diagnostic.
    assert!(!pairs.iter().any(|(f, _)| *f == "docs/valid-doc.md"));

    // Every invalid-doc-name diagnostic must carry error severity and an actionable fix hint.
    for d in diags
        .iter()
        .filter(|d| d["rule"].as_str() == Some("invalid-doc-name"))
    {
        assert_eq!(d["severity"], "error");
        let msg = d["message"].as_str().unwrap();
        assert!(
            msg.contains("kebab-case") && msg.contains("rename"),
            "missing actionable fix hint in message: {msg}"
        );
    }

    // No unexpected extra diagnostics (11 invalid-doc-name + 2 invalid-index-name = 13).
    assert_eq!(
        diags.len(),
        expected_invalid_docs.len() + 2,
        "unexpected diagnostics: {pairs:?}"
    );
}

#[test]
fn management_mode_allows_chinese_and_mixed_topic_filenames() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path();

    write(
        root,
        "README.md",
        concat!(
            "# Management Root\n\n",
            "- [Constitution](Constitution.md)\n",
            "- [使用指南](docs/使用指南.md)\n",
            "- [AI使用指南](docs/AI使用指南.md)\n",
            "- [Underscore](docs/my_design_note.md)\n",
            "- [Spaces](docs/My%20Guide.md)\n",
            "- [DoubleHyphen](docs/foo--bar.md)\n",
        ),
    );
    write(root, "Constitution.md", "# Constitution\n");
    write(root, "docs/使用指南.md", "# 使用指南\n");
    write(root, "docs/AI使用指南.md", "# AI使用指南\n");
    write(root, "docs/my_design_note.md", "# Design Note\n");
    write(root, "docs/My Guide.md", "# My Guide\n");
    write(root, "docs/foo--bar.md", "# Foo Bar\n");

    let out = Command::new(edm_bin())
        .args(["check", "--mode", "management", "--strict", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["mode"], "management");
    assert_eq!(json["passed"], true);
    assert_eq!(json["summary"]["errors"], 0);
    assert_eq!(json["summary"]["warnings"], 0);
}
