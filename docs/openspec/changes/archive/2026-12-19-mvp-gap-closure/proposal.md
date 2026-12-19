# Proposal

## Why

`mvp-user-proxy-baseline` 已完成核心模块与单元/集成测试基线，但仍存在实现与验证缺口：服务不可长期运行、部分 spec 已要求的约束未在运行路径强制、DNS/解析链路未完整接线、隔离环境泄漏验证缺失。需要一个补齐 change 收敛这些缺口，使 M1 达到可运行、可验收的最小闭环。

## What Changes

- 补齐服务运行时主循环：加载配置、初始化日志、启动 SOCKS5 监听与 DNS 监听、优雅关闭。
- 在 proxy 入站路径强制执行握手超时、空闲超时、连接/并发上限（与配置一致）。
- 补齐 DNS TCP 监听（与 UDP 一致走受控上游，不回退）；统一 DNS 错误处理。
- 将受控 DNS 解析接入域名连接路径：域名目标先经 `resolve_with_cache`，失败则阻断连接（不直连、不回退）。
- 清理增量实现遗留：移除不必要的 `#[allow(dead_code)]`，补齐模块接线与最小可观测字段。
- 补齐验证：敏感信息扫描/回归测试、`cargo audit`（环境具备时）与隔离网络泄漏验收脚本/记录。

## Capabilities

### New Capabilities
<!-- none (skip_specs: true) -->

### Modified Capabilities
<!-- none (skip_specs: true). This change closes implementation/verification gaps against behaviors already specified in mvp-user-proxy-baseline; no spec-level behavior change. -->

## Impact

- **受影响代码**：`src/main.rs`、`src/app/mod.rs`、`src/proxy/mod.rs`、`src/dns/mod.rs`、`src/transport/mod.rs`、`src/observability/mod.rs`、`tests/`、`config.example.toml`。
- **依赖**：可能新增 `tokio` 信号/时间用法（已在依赖中）；`cargo-audit` 作为工具链要求。
- **安全/隐私影响**：正向收敛已知缺口（减少未限流/未强制超时/解析旁路风险）。不引入系统级网络接管；不改变 Fail Closed/最小化/不透传内部身份等不变量。
- **风险**：若把 DNS 解析接入路径实现不当，可能引入错误阻断或缓存一致性问题；需用负向测试覆盖“不回退/不直连”。
