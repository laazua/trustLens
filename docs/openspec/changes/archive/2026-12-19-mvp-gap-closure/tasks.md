# Tasks

## 1. 运行时主循环与生命周期

- [x] 1.1 在 `src/app/mod.rs`/`src/main.rs` 实现可运行主循环：加载 TOML 配置、初始化日志、构建 Auth/Policy/Upstream/DnsForwarder/ConnectionPool、启动 SOCKS5 监听；验证 `cargo run -- config.example.toml` 可启动并监听（本地手工/集成测试）。
- [x] 1.2 实现优雅关闭（Ctrl-C/信号）：停止接收新连接、等待在途处理超时后退出；验证关闭时进程退出码为 0 且不 panic（测试或手工记录命令）。
- [x] 1.3 为运行时路径补齐失败语义：配置/依赖初始化失败时拒绝进入可转发状态并返回明确错误；验证非法配置启动失败的集成测试通过。

## 2. 入站限额与超时强制

- [x] 2.1 在 `src/proxy/mod.rs`（或 `app` accept 路径）强制并发上限（Semaphore）与握手超时；验证超时连接被关闭、并发超限被拒绝/等待策略符合配置的测试通过。
- [x] 2.2 为转发路径增加空闲超时与连接超时保护（复用配置 `idle_timeout_ms`/`connect_timeout_ms`）；验证空闲连接被回收、超时不导致直连的测试通过（含负向）。
- [x] 2.3 补齐 proxy 相关错误码/日志字段（不含敏感信息）；验证日志输出不包含凭据/正文/完整 URL。

## 3. DNS 补齐与接线

- [x] 3.1 在 `src/dns/mod.rs` 实现 TCP DNS 监听（长度前缀）并复用受控上游转发逻辑；验证 UDP/TCP 查询均可转发、上游超时不回退的测试通过。
- [x] 3.2 将 `resolve_with_cache()` 接入 `handle_client` 的域名目标路径：解析失败阻断连接；解析成功后按既定策略继续（记录选择：本地受控解析校验后仍向上游传域名或传解析结果）；验证 DNS 失败时不建立上游连接的集成测试通过。
- [x] 3.3 补齐 DNS 缓存 TTL/容量边界测试（过期不复用、容量不无界）；验证测试通过。

## 4. 清理与验证

- [x] 4.1 清理增量遗留：移除不必要的 `#[allow(dead_code)]`，将模块接线收敛到真实使用路径；验证 `cargo clippy --workspace --all-targets --all-features -- -D warnings` 通过。
- [x] 4.2 执行安全/依赖检查：运行 `cargo fmt --all -- --check`、`cargo test --workspace`、`cargo audit`（若工具存在）；验证结果并在报告中记录未执行项。
- [x] 4.3 补齐隔离网络泄漏验收脚本/步骤（IPv4/IPv6/DNS 无旁路、上游不可用阻断）；验证文档命令可执行或明确标注待环境，并记录证据路径。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "mvp-gap-closure"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "mvp-gap-closure"` / `openspec list --json` as supported by the installed CLI.
