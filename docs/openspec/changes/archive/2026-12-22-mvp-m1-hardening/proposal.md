# Proposal

## Why

M1 已有基础 Fail Closed/受控 DNS/隔离骨架，但存在运行路径缺口：DNS 监听未接入 subject 隔离缓存、ProtectionState 未接线、域名解析后仍交由上游 SOCKS5 二次解析，导致前三点承诺在边界条件下不够可靠。需要在不引入 TUN/系统接管的前提下加固 M1，并补齐可验证的泄漏防护证据（第四点 A）。

## What Changes

- **R1（已确认）**：域名目标经受控 DNS 解析成功后，使用解析结果 IP 建立上游 CONNECT；上游不得再次解析原始域名（消除二次 DNS 信任边界）。
- 将 DNS UDP/TCP 监听服务接入缓存与 subject 隔离语义（与现有 spec 一致，补齐运行路径）；DNS 服务初始化/运行失败纳入 Fail Closed 状态。
- 将 `ProtectionState` 接入运行时：启动校验通过后进入可转发状态；关键依赖失效/关闭时进入 degraded/blocked/shutdown，拒绝新受保护转发。
- 明确并强制 IPv6/UDP/未支持地址类型的处理：M1 不支持时必须显式拒绝并记录原因（不得静默回退或直连）。
- 补齐可观测但最小化的边界告警（显式代理模式、未接管系统网络）与敏感信息回归测试。
- 扩展沙箱/集成测试：验证无二次 DNS、DNS/上游失败阻断、无直连旁路、日志不泄露敏感信息。

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `controlled-dns-forwarding`: R1 要求连接使用受控解析结果；DNS 监听路径必须复用受控转发/缓存隔离语义；禁止上游二次解析域名。
- `traffic-policy-enforcement`: ProtectionState 必须接入真实运行时决策；服务/依赖失效时 Fail Closed；IPv6/UDP 等不支持传输在 M1 明确拒绝。
- `proxy-ingress`: 明确 IPv6 地址/UDP ASSOCIATE/未知地址类型的拒绝行为与错误语义；保持显式代理边界。
- `subject-session-isolation`: DNS 监听与解析缓存路径必须按 subject 隔离（含服务入口的 subject 上下文约束）。
- `config-observability-baseline`: 启动时暴露“仅保护显式代理流量/未接管系统网络”边界告警；补充状态/拒绝原因的最小化字段。

## Impact

- **代码**：`src/app/mod.rs`、`src/dns/mod.rs`、`src/proxy/mod.rs`、`src/transport/mod.rs`、`src/core/mod.rs`、`src/observability/mod.rs`、`tests/`、`tests/sandbox/`。
- **行为/契约**：域名连接路径从“本地校验+上游再解析”变为“本地受控解析+按 IP 连接”（R1）。属于 spec 级行为变更。
- **安全/隐私影响**：正向，减少 DNS 信任边界与泄漏面；不引入 TLS MITM；不记录敏感信息。
- **系统权限**：无。**不**引入 TUN/路由/防火墙/系统 DNS 接管；任何此类变更需单独 change 与显式确认。
- **残余风险**：M1 仍仅保护显式配置代理的流量；应用可绕过代理直连（无系统接管时无法强制）；上游出口与目标仍可见必要元数据；不承诺匿名。IPv6 若无受控支持则必须拒绝，可能影响部分目标可达性。
