# eucli-doc-manager (`edm`)

零污染的仓库文档体检与 Git 依赖锚点追踪命令行工具。

**职责边界**
- 负责：只读扫描文档树的死链、野文档、源码仓默认一跳直达硬门禁（`--max-depth`）、命名与路径纪律、越界与 AI 污染文件；检查文档对源码文件的 Git 提交锚点是否漂移，提供差异查看、锚点刷新与打点辅助，以及云端共享轻量文档门禁工作流。
- 不负责：不自动改写文档正文，不往目标仓库写入任何配置文件，不替代人工审查文档语义。

## 场景速查

- **文档体检与脉络总览**：运行 `edm check [path]` 扫描死链、野文档、一跳直达深度、命名/越界纪律与锚点状态（发版或提交前加 `--strict`）；用 `edm tree [path]` 查看文档脉络图，离线读指南跑 `edm guide`。
- **锚点绑定与漂移闭环**：用 `edm pin <doc> <files>...` 绑定低频边界文件，遇漂移按 `edm check` → `edm diff` → 核对更新文档 → `edm sync` 完成闭环。
- **改动验收**：按 [eucli-run.json](eucli-run.json) 执行快速本机门禁 `go -C .dev-tools run ./cmd/run-actions --root .. verify-fast`（覆盖 Go/Rust 静态检查、密钥扫描、文档体检、多栈基线、元自检与双栈单测），或经 `verify-all`（云端路由）/ `verify-all-local`（离线全量）执行完整验收。

## 完整总目录

### 一、专题文档（[文档总索引](docs/README.md)）

| 章节 | 干嘛的 | 什么时候翻阅 |
| --- | --- | --- |
| [使用指南](docs/usage.md) | 六大子命令（含 `tree` 文档脉络图与 `guide` 内嵌指南）、双扫描模式与默认一跳直达门禁、云端共享可复用工作流、退出码分级与 Git Hook 接入方式 | 首次使用 `edm`、接入本地/云端文档门禁、查看脉络图或刷新锚点时 |
| [依赖锚点语法](docs/anchor-syntax.md) | HTML 注释锚点格式、漂移与脏改动判定规则及低频边界文件选点原则 | 给文档绑定源码依赖锚点或排查锚点告警时 |
| [构建与测试](docs/development.md) | Rust 发布版编译、`rustfmt` / `clippy` 静态检查、统一验证底座编排、全量单元/端到端测试与自检方式 | 修改本工具源码或验证改动时 |

### 二、底座支撑与编排工具（[开发工具总索引](.dev-tools/README.md)）

| 模块 / 工具 | 干嘛的 | 什么时候翻阅 |
| --- | --- | --- |
| [共享支撑底座 (`common/`)](.dev-tools/common/README.md) | 零依赖公共支撑：自隔离会话、进程树回收、哨兵目录、零污染守卫、造数引擎、CI 路由与预览原语 | 扩展新验证原子、接入业务造数主题或编写隔离实机工具时 |
| [跨平台动作执行器 (`run-actions`)](.dev-tools/cmd/run-actions/README.md) | 读取 `eucli-run.json` 顺序编排薄封装动作，防循环依赖并跨平台透传退出码 | 维护组合验证入口或排查动作串行调度时 |
| [云端 CI 路由器 (`ci-route`)](.dev-tools/cmd/ci-route/README.md) | 将 `verify-all` / `verify-instances` 默认路由到 GitHub Actions 云端 CI（跑完自动归档日志）并保留 `*-local` 兜底 | 调整云端验证路由、排查未推送拦截或离线兜底时 |
| [云端日志滚动档案 (`ci-logs`)](.dev-tools/cmd/ci-logs/README.md) | 增量拉取最近 100 次云端测试与发版完整日志、作业耗时与汇总索引，自适应单仓/多分支空间落点并自带局部忽略 | 定期复盘云端耗时瓶颈、偶发抖动与历史失败根因时 |
| [测试数据生成器 (`eucli-testdata`)](.dev-tools/cmd/eucli-testdata/README.md) | **推荐日常开发与排障首选**：测试数据即代码（必备基底 + 主题原子 + 预设 + 冻结故障样本），外部目录注入与安全回收 | 日常开发、联调、压测、复现缺陷生成隔离数据或扩展业务主题时 |

### 三、独立验证原子（均可独立直调且自带负向反证）

| 验证原子 | 干嘛的 | 覆盖边界 |
| --- | --- | --- |
| [静态文档体检 (`verify-doc-check`)](.dev-tools/cmd/verify-doc-check/README.md) | 封装无状态 `edm` 执行严格文档与一跳直达门禁 | 死链、野文档、一跳深度超限、依赖锚点与临时目录双项负向反证 |
| [静态密钥扫描 (`verify-secret-scan`)](.dev-tools/cmd/verify-secret-scan/README.md) | 封装 `gitleaks` 执行工作区/暂存区/全量历史脱敏扫描 | `.gitleaks.toml` 官方规则继承校验与运行时合成陷阱负向反证 |
| [静态代码检查 (`verify-static-lint`)](.dev-tools/cmd/verify-static-lint/README.md) | 统一执行 `gofmt`、`go vet` 与 `golangci-lint`（含配置核验与串行锁保护） | `.dev-tools` Go 模块的编译/类型/广义 Lint 规则门禁 |
| [单一事实源基线 (`verify-ssot`)](.dev-tools/cmd/verify-ssot/README.md) | 通用基线 + 模板提示：自动核对现存根清单版本一致性并输出五类单一事实源按仓核查方向 | 多清单版本漂移/畸形清单拦截、按需跳过缺失清单与定制引导 |
| [多栈 Lint 配置基线 (`verify-lint-baseline`)](.dev-tools/cmd/verify-lint-baseline/README.md) | 通用基线 + 模板提示：递归扫描并核对现存 Rust/TS/Python 严格 Lint 配置基线（`LINT-09/10/11`） | 本仓 `Cargo.toml` `[lints.clippy]` 严格基线与多栈扩展引导 |
| [硬编码超时反模式基线 (`verify-timeout-baseline`)](.dev-tools/cmd/verify-timeout-baseline/README.md) | 通用基线 + 模板提示：全仓扫描非测试 Go 与 JS/TS 裸写硬编码超时（`AP-01`） | Go `http.Client.Timeout` / `context.WithTimeout` 拦截与跨语言定制引导 |
| [测试体系元自检 (`verify-test-system`)](.dev-tools/cmd/verify-test-system/README.md) | 校验仓库测试与治理体系自身是否遵守全部技术栈无关硬性规范 | 导入与同级隔离、原子独立性、`.golangci.yml`/密钥/Git/CI（`CI-01`/`CI-02`）、单文件行数上限（`SIZE-01`）、模板印记与洁净度 |
| [隔离与进程树自检 (`verify-isolation`)](.dev-tools/cmd/verify-isolation/README.md) | 以真实独立探针二进制验证多实例隔离与零污染契约 | 并发端口/数据隔离、锁与端口冲突拒绝、参数优先级、孙进程清零与零污染 |
| [测试数据基线与端到端验收 (`verify-testdata`)](.dev-tools/cmd/verify-testdata/README.md) | 通用基线 + 模板提示：校验 `eucli-testdata` 目录与全生命周期确定性契约，并提醒日常推荐用法及按仓接入业务主题 | `--static` 快速目录核验与模板提示接入 `verify-static`，全套确定性/防重追加/路径守卫/安全回收与零污染黑盒验收接入 `verify-instances-local` |
| [可复现构建验收 (`verify-repro-build`)](.dev-tools/cmd/verify-repro-build/README.md) | 双独立临时目录与独立缓存下核验产物逐字节一致 | Go 静态可复现编译、通用命令文件与归档逐项差异定位及工作区零污染 |
| [性能基准验收 (`verify-benchmark`)](.dev-tools/cmd/verify-benchmark/README.md) | 预热加多轮采样的中位数/P95 性能门禁原子 | 内置自基准与外部命令基准、绝对阈值与基线 JSON 回归退化双重门禁 |

### 四、按仓定制占位入口（已按纯离线 Rust CLI 裁剪保留）

| 占位入口 | 对应场景 | 处理方式 |
| --- | --- | --- |
| [功能正确性 (`verify-functional`)](.dev-tools/cmd/verify-functional/README.md) | 业务逻辑契约、异常分支、历史回归与属性/模糊测试 | 运行查看指引；就地补齐后摘牌 |
| [子进程安全与进程树 (`verify-subprocess-safety`)](.dev-tools/cmd/verify-subprocess-safety/README.md) | 业务派生外部 `git` 子进程的限流、防洪与超时进程树清理 | 运行查看指引；就地补齐后摘牌 |
| [安全策略判定 (`verify-security-policy`)](.dev-tools/cmd/verify-security-policy/README.md) | 路径穿越守卫、越界链接与锚点路径校验策略 | 运行查看指引；就地补齐后摘牌 |
| [云端构建缓存互通 (`verify-build-cache`)](.dev-tools/cmd/verify-build-cache/README.md) | 核对日常 CI 与发版工作流 Cargo 依赖与编译缓存互通 | 运行查看指引；就地补齐后摘牌 |

## 发布（Release）

- **默认方式（云端发布）**：在 GitHub Actions 手动触发 [`.github/workflows/release.yml`](.github/workflows/release.yml)（或命令行执行 `gh workflow run release.yml -f dry_run=true` 预演、`gh workflow run release.yml` 正式发布）。底层调用 Layer-2 领域发布仓 `eucli-projects/eucli-cli-release-workflows/.github/workflows/release-cli.yml@main`（运行时动态拼接 Layer-1 纯核 `eucli-projects/release-workflows`），构建产物后发布到本仓 GitHub Releases 并原子更新 `eucli-projects/eucli-cli-release` 的 `catalog.json`；组织公开仓自动继承 `INDEX_REPO_TOKEN`。
- **可选方式（本地发布）**：仅在明确要求本地执行时，使用同一套零依赖 Layer-2 领域引擎 `eucli-projects/eucli-cli-release-workflows`（`node <eucli-cli-release-workflows>/bin/cli-release.mjs --core <release-workflows> --repo . ...`，运行时拼接 Layer-1 纯核 `eucli-projects/release-workflows`），不使用已退役的旧版外部发布 CLI。

<!-- edm-dep: eucli-run.json @ 5699a27153d1 -->
