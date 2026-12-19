# Proposal

## Why

trustLens 当前只有文档约束，没有可验证的运行时能力。需要一个最小用户态 MVP，把“显式授权、会话/主体隔离、受控 DNS、Fail Closed”从原则落成可测试的系统行为，作为后续 TUN/系统接管能力的安全基线。

## What Changes

- 新增一个用户态 SOCKS5 代理入口（仅 TCP CONNECT），默认监听本地回环。
- 新增基于静态凭据的 subject 认证与会话生命周期，未授权请求默认拒绝。
- 新增按 `subject/session` 隔离键隔离会话状态、DNS 缓存与上游连接上下文的要求。
- 新增默认拒绝的策略判定：仅允许显式策略命中的目标；策略缺失/冲突/不可判定时 Fail Closed。
- 新增单一受控上游出口模型：受保护流量只允许走配置的上游出口；上游不可用/失败/超时时阻断，不直连回退。
- 新增内置受控 DNS 转发器（本地 UDP/TCP 监听）与隔离缓存；不接管系统 DNS。
- 新增 TOML 配置校验与结构化日志白名单（不记录敏感数据）。
- 新增 MVP 验收测试要求（授权、泄漏/旁路、Fail Closed、隔离、日志敏感字段）。
- 不包含：UDP ASSOCIATE、HTTP CONNECT、direct 出口、TUN/nftables/netlink、系统路由/DNS 接管、WireGuard、多租户、管理 API、热更新。

## Capabilities

### New Capabilities
- `proxy-ingress`: SOCKS5 TCP CONNECT 入站代理能力（本地监听、协议处理、连接生命周期、拒绝未授权入口）。
- `subject-session-isolation`: subject 认证上下文、会话生命周期与 `subject/session` 隔离键约束。
- `traffic-policy-enforcement`: 默认拒绝、显式放行、单一上游出口约束与 Fail Closed 决策。
- `controlled-dns-forwarding`: 受控 DNS 转发、上游选择、缓存隔离与 DNS 失败阻断行为。
- `config-observability-baseline`: 配置加载/校验、安全默认值与日志/错误脱敏基线。

### Modified Capabilities
- （无。`openspec/specs/` 当前为空，且本 change 不修改既有已批准 spec。）

## Impact

- **受影响代码（未来实现）**：`src/app`、`config`、`core`、`identity`、`session`、`policy`、`proxy`、`dns`、`transport`、`observability`（按架构文档分阶段落地）。
- **API/协议**：新增 SOCKS5 TCP CONNECT 入站协议面与本地 DNS 转发器协议面（具体字段/错误语义由 specs 定义）。
- **依赖（待评估）**：Tokio、serde/toml、tracing、thiserror/anyhow；SOCKS5/DNS 实现需在实现 change 中评估成熟依赖与许可证/维护状态。
- **系统/权限**：M1 仅用户态监听本地端口，不修改 TUN/路由/防火墙/系统 DNS；任何系统级网络变更需单独 OpenSpec change 与显式确认。
- **安全/隐私影响**：降低本地未授权转发与明文策略绕过风险；通过隔离降低跨会话关联；通过 Fail Closed 降低上游故障时直连泄漏风险。残余风险：M1 不接管系统 DNS/路由，系统内其他程序仍可能绕过代理；浏览器指纹/账号登录/终端恶意软件/上游服务商仍可产生关联。
- **数据处理/生命周期**：M1 仅处理运行所需最小元数据（监听地址、目标地址/端口、subject/session 标识、策略结果、必要错误码）；敏感凭据与请求正文不落日志；DNS/连接上下文按会话/配置 TTL 清理，持久化范围需在 specs 中限定。
