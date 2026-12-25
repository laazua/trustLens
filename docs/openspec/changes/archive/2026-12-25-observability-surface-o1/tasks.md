# Tasks

## 1. 状态与计数模型

- [x] {k} 在 `src/observability/mod.rs` 定义白名单状态/原因码计数结构（原子/锁保护）并补单测验证无敏感字段。
- [x] {k} 在 `src/app/mod.rs` 接入 ProtectionState 与拒绝/失败原因码计数；补测试验证 Fail Closed 时 ready=false。

## 2. 本地观测端点

- [x] {k} 在 `src/config/mod.rs` 增加 observability 端点配置（默认回环/可禁用/非回环显式允许）；补配置校验测试。
- [x] {k} 实现 `/healthz` `/readyz` `/status` 本地只读端点与白名单 JSON；补集成测试验证回环默认与字段白名单。

## 3. 文档与验证

- [x] {k} 更新 `README.md`、`config.example.toml`、`docs/testing/mvp-acceptance.md` 说明观测端点与安全默认值。
- [x] 3.2 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace`，记录结果。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "observability-surface-o1"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
