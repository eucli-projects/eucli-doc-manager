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
