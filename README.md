# eucli-doc-manager (`edm`)

零污染的仓库文档体检与 Git 依赖锚点追踪命令行工具。

**职责边界**
- 负责：只读扫描文档树的死链、野文档、命名与路径纪律、源码仓越界与 AI 污染文件；检查文档对源码文件的 Git 提交锚点是否漂移，并提供差异查看、锚点刷新与打点辅助。
- 不负责：不自动改写文档正文，不往目标仓库写入任何配置文件，不替代人工审查文档语义。

## 导航

| 文档 | 干嘛的 | 什么时候必读 |
| --- | --- | --- |
| [文档总索引](docs/README.md) | 全部专题文档入口（用法、退出码、锚点语法、开发验证） | 首次使用 `edm`、接入 Git Hook 或开发维护本工具时 |

## 发布（Release）

- **默认方式（云端发布）**：在 GitHub Actions 手动触发 [`.github/workflows/release.yml`](.github/workflows/release.yml)（或命令行执行 `gh workflow run release.yml -f dry_run=true` 预演、`gh workflow run release.yml` 正式发布）。底层调用 Layer-2 领域发布仓 `eucli-projects/eucli-cli-release-workflows/.github/workflows/release-cli.yml@main`（运行时动态拼接 Layer-1 纯核 `eucli-projects/release-workflows`），构建产物后发布到本仓 GitHub Releases 并原子更新 `eucli-projects/eucli-cli-release` 的 `catalog.json`；组织公开仓自动继承 `INDEX_REPO_TOKEN`。
- **可选方式（本地发布）**：仅在明确要求本地执行时，使用同一套零依赖 Layer-2 领域引擎 `eucli-projects/eucli-cli-release-workflows`（`node <eucli-cli-release-workflows>/bin/cli-release.mjs --core <release-workflows> --repo . ...`，运行时拼接 Layer-1 纯核 `eucli-projects/release-workflows`），不使用已退役的旧版外部发布 CLI。
