> 归属：[文档总索引](README.md)

# 构建与测试

本工具使用 Rust（edition 2021）构建，底层直接调用系统 `git` 命令，无额外本地 C 库依赖；仓库级测试与治理底座位于物理隔离的 [`.dev-tools/`](../.dev-tools/README.md)（纯标准库 Go、零第三方依赖），并通过 [`eucli-run.json`](../eucli-run.json) 统一挂载 Rust 与底座动作。

## 常用命令

```bash
# 快速本机统一门禁（Go/Rust 静态检查、密钥扫描、文档体检、多栈基线、元自检与双栈单测）
go -C .dev-tools run ./cmd/run-actions --root .. verify-fast

# 完整验证：默认经 ci-route 路由至云端 CI（离线本机验收改跑 verify-all-local）
go -C .dev-tools run ./cmd/run-actions --root .. verify-all
go -C .dev-tools run ./cmd/run-actions --root .. verify-all-local

# 编译发布版单二进制（Windows 位于 target/release/edm.exe，Linux 位于 target/release/edm）
cargo build --release

# 单独运行 Rust 格式检查、严格 Clippy 与单元/端到端测试
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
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
