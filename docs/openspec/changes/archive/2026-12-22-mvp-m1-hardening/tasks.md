# Tasks

## 1. R1 受控 DNS 解析结果接入连接路径

- [x] 1.1 在 `src/dns/mod.rs` 增加从 DNS 响应提取受支持地址的函数（首个可用 A 记录；无可用地址返回错误），并补单元测试覆盖成功/无答案/畸形响应。
- [x] 1.2 在 `src/app/mod.rs` 将域名 CONNECT 路径改为“受控解析 -> 使用解析 IP 连接上游”（R1），解析失败/无可用地址时阻断；补集成测试验证上游收到的是 IP 目标而非域名。
- [x] 1.3 为 R1 增加负向测试：上游 DNS 失败或返回无可用地址时不建立上游连接（计数不增），验证 `cargo test --workspace` 通过。

## 2. ProtectionState 运行时接线与 Fail Closed

- [x] {k} 在 `src/core/mod.rs`/`src/app/mod.rs` 将 `ProtectionState` 接入启动与请求决策（启动就绪 Up，关键依赖失败/关闭进入 Blocked/Shutdown），补单元测试覆盖非 Up 状态拒绝新转发。
- [x] {k} 将 DNS 服务启动/运行失败处理为可观测的降级/阻断语义（不静默继续提供不安全转发），补测试或可观测日志断言验证失败路径。
- [x] {k} 补齐代理入站对不支持地址类型/UDP/非法请求的显式拒绝测试（含 IPv6 地址类型按当前支持策略的预期行为），验证无 panic/无直连。

## 3. DNS 监听隔离与边界告警

- [x] {k} 调整 `src/dns/mod.rs` 监听服务：明确不复用代理 subject 缓存（或使用独立非 subject 共享路径），保持本地受控上游不回退；补测试验证监听路径不返回跨 subject 代理缓存条目。
- [x] {k} 在 `src/app/mod.rs`/`src/observability/mod.rs` 增加启动边界告警（仅保护显式代理流量、未接管系统网络），并补测试验证日志不含敏感字段。
- [x] {k} 更新 `config.example.toml`/`README.md`/`docs/testing/mvp-acceptance.md` 说明 R1 语义与边界；验证文档命令可执行。

## 4. 泄漏回归证据

- [x] {k} 扩展 `tests/sandbox/leak_test.py`：增加“域名经代理时 mock upstream 看到 IP 连接（无域名二次解析）”与 DNS 失败阻断断言，验证脚本 PASS。
- [x] {k} 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace` 并记录结果；`cargo audit` 如可用则执行并记录。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "mvp-m1-hardening"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "mvp-m1-hardening"` / `openspec list --json`.
