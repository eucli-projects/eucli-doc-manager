> 归属：[文档总索引](README.md)

# 使用指南

`edm` 是纯本地零配置 CLI，默认遵守目标仓库的 `.gitignore` 并跳过 `.git`、`node_modules`、`target`、`dist` 等构建目录。临时需要跳过特定路径时，通过 `--ignore <glob>`（可多次传入）指定。

详细参数与选项以 `edm --help` 与 `edm <subcommand> --help` 为准。

## 核心子命令

| 子命令 | 作用 | 是否写入文件 |
| --- | --- | --- |
| `edm check [path]` | 扫描文档结构、边界规则与锚点状态 | 纯只读 |
| `edm tree [path]` | 输出仓库文档脉络图（默认按文件夹展开，`-L 1/2/3` 三档详细度，可选 `--by-links`） | 纯只读 |
| `edm diff [target]` | 输出漂移/脏锚点对应的 `git diff` | 纯只读 |
| `edm sync [target]` | 将过期锚点刷新为对应文件最新提交 ID（支持 `--dry-run`） | 仅改写锚点注释行 |
| `edm pin <doc> <files>...` | 为指定文档追加或更新文件的最新依赖锚点（支持 `--dry-run`） | 仅写入锚点注释行 |
| `edm guide [topic]` | 输出内嵌使用指南（`list` / `usage` / `anchors` / `all`） | 纯只读 |

## 双扫描模式与一跳直达门禁

通过 `--mode auto|source|management` 指定（默认 `auto`），通过 `--max-depth <N>` 控制从根 `README.md` 出发的最大链接跳数：

- **`source`（源码仓模式）**：执行全量检查——死链、无人链接的野文档、**默认最大跳数 1（一跳直达硬门禁，`depth-exceeded`）**、小写 `readme.md` / `index.md`（`invalid-index-name`）、**专题文档英文小写 kebab-case 命名（`invalid-doc-name`，仅豁免各目录索引 `README.md` 及仓根标准大写文件 `CHANGELOG.md` / `LICENSE.md` / `CONTRIBUTING.md` / `SECURITY.md` / `CODE_OF_CONDUCT.md`）**、绝对路径与废弃 `.dev-management/`、越界引用仓外或 `management/`、AI 工具污染文件（如 `AGENTS.md` / `CLAUDE.md`），以及全部锚点检查。确需放宽跳数时可显式传 `--max-depth <N>`（`0` 表示不限制）。
- **`management`（管理区模式）**：目标目录名为 `management` 时自动启用。默认不限制最大跳数，放行向同级源码仓的单向引用，不限制专题文档为英文 kebab-case（允许中文或中英混合命名），并跳过 `tasks/` 与 `archive/` 下的野文档与索引命名检查；其余死链、路径与锚点检查照常执行。

## 云端轻量文档门禁（共享可复用工作流）

本仓库直接提供零编译的共享云端工作流 `.github/workflows/reusable-doc-check.yml`（在 `ubuntu-latest` 上下载并校验 `edm` 发布包 SHA-256，十几秒完成全仓严格体检），任意业务仓库只需增加一个十行薄工作流即可接入：

```yaml
jobs:
  doc-check:
    uses: eucli-projects/eucli-doc-manager/.github/workflows/reusable-doc-check.yml@main
```

## 退出码与分级

- **`0`**：通过（默认模式下仅存在 Warning 时仍返回 `0`）。
- **`1`**：检查不通过（存在任意 Error；或传入 `--strict` 且存在 Warning）。
- **`2`**：参数错误、路径不存在、或执行 Git 依赖操作时不在 Git 仓库内。

## 接入 Git Hook 建议

- **`pre-commit`**：运行 `edm check`（不加 `--strict`）。死链、野文档、越界与 AI 污染直接阻断提交；锚点脏改动仅打印提醒，避免“尚未提交就没有新提交 ID”的死锁。
- **`pre-push` 或发版前体检**：运行 `edm check --strict`，在提交 ID 已生成后强制卡住未核对的漂移锚点。
