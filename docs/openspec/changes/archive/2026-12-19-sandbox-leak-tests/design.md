# Design

## Context

见 `proposal.md`。当前已有 52 个逻辑测试和一次手工 netns 阻断探测，但缺少“可直连对照”拓扑。环境已确认 `unshare -rn`、`ip`、`nft` 可用。

## Goals / Non-Goals

**Goals:**
- 用隔离 netns 构造可重复泄漏测试，区分“环境不可达”与“代理阻断”。
- 产出可本地执行的脚本与明确通过/失败条件。

**Non-Goals:**
- 不做真实互联网验证。
- 不覆盖浏览器指纹/应用层泄漏。
- 不修改系统全局网络。

## Decisions

### D1: 用户命名空间优先
- **选择**：优先 `unshare -rn` + loopback/veth；失败时回退 `ip netns`（需权限）并给出跳过原因。
- **原因**：可在非 root 环境运行；避免宿主机污染。

### D2: 对照拓扑
- **选择**：最小 3 域：`client`（运行 socks5 客户端）/`proxy`（运行 trustlens）/`egress`（mock upstream + mock DNS + 可选“internet”监听）。
  - client 只能到 proxy。
  - proxy 只能到 egress（受控出口）。
  - egress 监听“目标服务”和“DNS 上游”；另开一个不在策略/配置中的“直连目标”用于泄漏对照。
- **原因**：能证明流量是否绕过上游。

### D3: 断言
- **选择**：
  - 正向：允许目标经 SOCKS5 成功，egress upstream 计数+1。
  - 负向：上游不可用/DNS 不可用时客户端失败，egress 目标连接计数不变。
  - 旁路：proxy ns 内直接 TCP 连接 egress 直连目标失败/无路由（拓扑保证）；记录观察值。
- **原因**：把 Fail Closed 与无旁路都可观测。

## Risks / Trade-offs

- [假通过：无路由导致失败] → 必须先做对照：不经代理的直连在同拓扑下确实不可达/可达性符合预期。
- [userns 能力差异] → 脚本开头做 capability 探测，不满足则 `SKIP` 并返回约定码。
- [时序抖动] → 固定超时与重试上限，日志落 `/tmp`。

## Migration Plan

- 新增脚本与文档；不影响现有 `cargo test`。
- 回滚：删除脚本/文档即可。
