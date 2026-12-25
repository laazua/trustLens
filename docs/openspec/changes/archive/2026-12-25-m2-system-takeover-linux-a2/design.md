# Design

## Context

见 `proposal.md`（Why）。M1 仅保护显式配置到 SOCKS5 的流量。M2(A2/P1/D1) 在 Linux 上增加可选的范围化系统接管，但不改变“不承诺匿名”、Fail Closed、最小权限等不变量。

## Goals / Non-Goals

**Goals:**
- 让被选中范围的流量无法绕过受控通道（或被阻断）。
- 保持低权限主进程 + 最小特权助手边界。
- 可验证、可回滚、默认关闭。

**Non-Goals:**
- 不做全机默认接管。
- 不修改 resolv.conf/systemd-resolved。
- 不支持非 Linux；不做 GUI/管理 API。
- 不承诺匿名或反 DPI/TLS 指纹。

## Decisions

### D1: A2 范围选择器
- **选择**：首版支持 uid + cgroup 选择器；nftables 按 meta skuid/cgroup 匹配打 fwmark，路由表按 fwmark 导入 TUN。
- **原因**：覆盖本机多用户/服务场景，爆炸半径可控。
- **备选**：全机默认路由。放弃：远程管理风险高。

### D2: P1 特权助手
- **选择**：`trustlens-helper`（独立二进制/子命令）接收版本化 JSON 指令（apply/rollback/status），仅执行白名单 nftables/route/tun 操作；主进程不持有 CAP_NET_ADMIN。
- **原因**：缩小特权面；便于审计。
- **备选**：主进程 root。放弃：面太大。

### D3: D1 DNS 重定向
- **选择**：nftables 对选中范围 UDP/TCP 53 DNAT/redirect 到本地 trustlens DNS；对选中范围 TCP/UDP 853 及其他外发 DNS 端口 DROP/REJECT（按策略）并记录原因。
- **原因**：不改系统 DNS 文件，回滚简单；与范围选择器一致。
- **备选**：改 resolv.conf。放弃：侵入、回滚复杂。

### D4: Fail Closed 与原子回滚
- **选择**：apply 采用事务化步骤：生成规则->校验->应用->验证->提交；任一步失败自动 rollback。规则失效时默认阻断选中范围。
- **原因**：避免半应用导致旁路或断网不可恢复。

### D5: 管理豁免
- **选择**：显式配置豁免（如本地管理 SSH 端口/管理 CIDR/loopback）；默认不豁免除 loopback 必需项。
- **原因**：降低 A2 误伤；仍需用户显式确认。

## Risks / Trade-offs

- [远程 SSH 被阻断] → 显式豁免+apply 前预检查+回滚计时器（后续）/手工 rollback。
- [特权助手被滥用] → 白名单动作、固定 schema 校验、最小能力、审计日志。
- [DoH/非53 DNS 绕过] → 选中范围默认阻断；后续能力单独覆盖。
- [nftables/TUN 内核差异] → 启动前能力探测，失败拒绝 apply。

## Migration Plan

- 默认 `takeover.enabled=false`。
- 启用流程：生成配置 -> `status` -> `apply`（显式）-> 验证 -> 需要时 `rollback`。
- 回滚：`rollback` 删除 trustlens nftables table/路由/fwmark 规则/TUN；无残留。

## Open Questions

- 回滚计时器（自动回滚）是否纳入 M2 首版还是后续 change（不影响 A2/P1/D1 核心语义）。
