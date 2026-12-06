> 归属：[文档总索引](README.md)

# 构建与测试

本工具使用 Rust（edition 2021）构建，底层直接调用系统 `git` 命令，无额外本地 C 库依赖。

## 常用命令

```bash
# 编译发布版单二进制（产物位于 target/release/edm.exe）
cargo build --release

# 运行全部单元测试与端到端集成测试
cargo test

# 用刚编出的 edm 对本仓库做只读自检
cargo run -- check .
```
