# eucli-doc-manager (`edm`)

零污染的仓库文档体检与 Git 依赖锚点追踪命令行工具。

**职责边界**
- 负责：只读扫描文档树的死链、野文档、源码仓默认一跳直达硬门禁（`--max-depth`）、命名与路径纪律、越界与 AI 污染文件；检查文档对源码文件的 Git 提交锚点是否漂移，提供差异查看、锚点刷新与打点辅助，以及云端共享轻量文档门禁工作流。
- 不负责：不自动改写文档正文，不往目标仓库写入任何配置文件，不替代人工审查文档语义。

## 场景速查

- **文档体检与脉络总览**：运行 `edm check [path]` 扫描死链、野文档、一跳直达深度、命名/越界纪律与锚点状态（发版或提交前加 `--strict`）；用 `edm tree [path]` 查看文档脉络图，离线读指南跑 `edm guide`。
- **锚点绑定与漂移闭环**：用 `edm pin <doc> <files>...` 绑定低频边界文件，遇漂移按 `edm check` → `edm diff` → 核对更新文档 → `edm sync` 完成闭环。
- **改动验收**：按 [eucli-run.json](eucli-run.json) 执行 `fmt-check`、`clippy`、`test` 与 `cargo run -- check --strict .`（云端 CI 查看用 `ci-status` / `ci-watch`）。

## 完整总目录

### 专题文档（[文档总索引](docs/README.md)）

| 章节 | 干嘛的 | 什么时候翻阅 |
| --- | --- | --- |
| [使用指南](docs/usage.md) | 六大子命令（含 `tree` 文档脉络图与 `guide` 内嵌指南）、双扫描模式与默认一跳直达门禁、云端共享可复用工作流、退出码分级与 Git Hook 接入方式 | 首次使用 `edm`、接入本地/云端文档门禁、查看脉络图或刷新锚点时 |
| [依赖锚点语法](docs/anchor-syntax.md) | HTML 注释锚点格式、漂移与脏改动判定规则及低频边界文件选点原则 | 给文档绑定源码依赖锚点或排查锚点告警时 |
| [构建与测试](docs/development.md) | Rust 发布版编译、`rustfmt` / `clippy` 静态检查、全量单元/端到端测试与自检方式 | 修改本工具源码或验证改动时 |

## 发布（Release）

- **默认方式（云端发布）**：在 GitHub Actions 手动触发 [`.github/workflows/release.yml`](.github/workflows/release.yml)（或命令行执行 `gh workflow run release.yml -f dry_run=true` 预演、`gh workflow run release.yml` 正式发布）。底层调用 Layer-2 领域发布仓 `eucli-projects/eucli-cli-release-workflows/.github/workflows/release-cli.yml@main`（运行时动态拼接 Layer-1 纯核 `eucli-projects/release-workflows`），构建产物后发布到本仓 GitHub Releases 并原子更新 `eucli-projects/eucli-cli-release` 的 `catalog.json`；组织公开仓自动继承 `INDEX_REPO_TOKEN`。
- **可选方式（本地发布）**：仅在明确要求本地执行时，使用同一套零依赖 Layer-2 领域引擎 `eucli-projects/eucli-cli-release-workflows`（`node <eucli-cli-release-workflows>/bin/cli-release.mjs --core <release-workflows> --repo . ...`，运行时拼接 Layer-1 纯核 `eucli-projects/release-workflows`），不使用已退役的旧版外部发布 CLI。

<!-- edm-dep: eucli-run.json @ 04e63fdaf50d -->
