# Proposal

## Why

M1/R1 当前仅提取 A 记录，IPv6-only 域名会被 Fail Closed，IPv6 支持不完整。需要在保持受控 DNS 与 Fail Closed 的前提下补齐 AAAA/IPv6 行为一致性。

## What Changes

- 支持 AAAA DNS 查询与响应地址提取；R1 选择策略为 `V1`：A 优先，无可用 A 再 AAAA。
- 域名解析结果（A/AAAA）均须来自受控上游；无可用受支持地址时 Fail Closed。
- 代理入站 IPv6 目标地址与上游 IPv6 连接纳入同一策略/状态机/隔离规则。
- 增加 IPv6/AAAA 单测、集成测试与沙箱回归证据。

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
- `controlled-dns-forwarding`: 增加 AAAA 受控解析与 A/AAAA 选择语义；保持不回退、不二次解析。
- `traffic-policy-enforcement`: IPv6 目标与解析结果遵循同一默认拒绝/Fail Closed/受控出口约束。
- `proxy-ingress`: 明确 IPv6 地址目标在支持路径下的处理与不支持场景的显式拒绝。

## Impact

- **代码**：`src/dns/mod.rs`、`src/app/mod.rs`、`src/proxy/mod.rs`、`src/core/mod.rs`（如需）、测试/沙箱。
- **安全/隐私影响**：正向消除 IPv6-only 误阻断同时保持受控解析；不得引入 DNS 回退或直连。
- **残余风险**：Happy Eyeballs 未实现；IPv6 上游不可达时 Fail Closed。
