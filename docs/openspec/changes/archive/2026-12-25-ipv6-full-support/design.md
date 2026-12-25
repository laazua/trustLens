# Design

## Context

见 `proposal.md`。R1 当前仅提取 A 记录并用 IPv4 连接上游。`TargetAddr`/SOCKS5 已能表示 IPv6。

## Goals / Non-Goals

**Goals:** A/AAAA 受控解析、V1 选择、IPv6 目标一致策略/Fail Closed、测试证据。
**Non-Goals:** Happy Eyeballs、IPv6 系统接管（属 M2-1）、DoH/DoT。

## Decisions

### D1: V1 选择顺序
- **选择**：先查 A；无可用 A 时查 AAAA；都无则 Fail Closed。可配置未来扩展，M2 首版固定 V1。
- **原因**：兼容性高，实现小。

### D2: DNS 提取
- **选择**：新增 `extract_first_aaaa`/通用提取；`resolve_with_cache` 按 qtype 缓存（已支持 key）。
- **原因**：复用现有缓存隔离。

### D3: 连接
- **选择**：解析结果为 `IpAddr`（V4/V6）统一走 `TargetAddr::ip`；上游 SOCKS5 使用对应 ATYP。
- **原因**：最小改动。

## Risks / Trade-offs

- [IPv6 上游不通] → Fail Closed。
- [双栈慢] → 串行两次查询（可接受，后续优化）。

## Migration Plan

无配置破坏。回滚即回退版本。

## Open Questions

无。
