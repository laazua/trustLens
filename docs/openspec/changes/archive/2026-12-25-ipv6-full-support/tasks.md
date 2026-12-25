# Tasks

## 1. DNS AAAA 支持

- [x] {k} 在 `src/dns/mod.rs` 增加 AAAA 查询/响应提取函数与单测（成功/无答案/畸形/rcode）。
- [x] {k} 实现 V1 解析选择（A 优先，AAAA 回退）并复用 subject 隔离缓存；补单测覆盖 A 优先与 AAAA 回退。

## 2. 代理/上游 IPv6 路径

- [x] {k} 在 `src/app/mod.rs`/`src/transport/mod.rs` 接入 IPv6 解析结果建连（R1 语义不变）；补集成测试验证 IPv6-only 域名走 AAAA 结果且不上游二次解析。
- [x] {k} 补 SOCKS5 IPv6 目标与无可用地址 Fail Closed 测试（含无直连计数断言）。

## 3. 文档与验证

- [x] {k} 更新 `README.md`/`docs/testing/mvp-acceptance.md` 说明 IPv6/AAAA 支持与 V1 策略。
- [x] {k} 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace`，记录结果。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "ipv6-full-support"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
