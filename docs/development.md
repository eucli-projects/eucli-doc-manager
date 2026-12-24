> 归属：[文档总索引](README.md)

# 构建与测试

本工具使用 Rust（edition 2021）构建，底层直接调用系统 `git` 命令，无额外本地 C 库依赖。

## 常用命令

```bash
# 编译发布版单二进制（Windows 位于 target/release/edm.exe，Linux 位于 target/release/edm）
cargo build --release

# 格式检查与静态检查
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings

# 运行全部单元测试与端到端集成测试
cargo test

# 用刚编出的 edm 对本仓库做只读自检
cargo run -- check --strict .

# 通过 eucli-run 查看与低频跟踪云端 CI（30 秒安全间隔）
eucli-run run eucli-doc-manager ci-status
eucli-run run eucli-doc-manager ci-watch -- <run-id>
```

## 发布（Release）

- **默认方式（云端发布）**：在 GitHub Actions 手动触发 [`.github/workflows/release.yml`](../.github/workflows/release.yml)（例如 `gh workflow run release.yml -f dry_run=true` 预演，`gh workflow run release.yml` 正式发布）。底层调用 Layer-2 领域发布仓 `eucli-projects/eucli-cli-release-workflows/.github/workflows/release-cli.yml@main`（运行时动态拼接 Layer-1 纯核 `eucli-projects/release-workflows`），成品发布到本仓 GitHub Releases 并原子更新 `eucli-projects/eucli-cli-release` 的 `catalog.json`；组织公开仓自动继承 `INDEX_REPO_TOKEN`。
- **可选方式（本地发布）**：仅在明确要求本地执行时，使用同一套零依赖 Layer-2 领域引擎 `eucli-projects/eucli-cli-release-workflows`（`node <eucli-cli-release-workflows>/bin/cli-release.mjs --core <release-workflows> --repo . ...`，运行时拼接 Layer-1 纯核 `eucli-projects/release-workflows`），不使用已退役的旧版外部发布 CLI。
