# Proposal

## Why

M1 只能保护显式配置走 SOCKS5 的流量，未配置/绕过代理的流量仍可直连，无法满足“强制进入受控通道”的场景。M2 需要在 Linux 上提供可选、可回滚、最小权限的系统级接管能力（限定范围），在不承诺匿名的前提下收敛旁路面。

## What Changes

- 新增 Linux 可选系统接管模式（默认关闭）：按 uid/cgroup/fwmark 范围（A2）将选中流量导入 trustlens TUN，非选中流量保持原样。
- 新增最小特权助手（P1）：主进程低权限；助手仅执行白名单 `apply/rollback/status` 动作，默认不自动执行，需显式确认。
- 新增 nftables/路由规则：选中范围流量进入受控路径；选中范围的直连出口默认阻断（Fail Closed）。
- 新增 DNS 接管（D1）：对选中范围 UDP/TCP 53 重定向到 trustlens 本地 DNS；选中范围 DoT(853)/其他外发 DNS 默认阻断；不改 resolv.conf/systemd-resolved。
- 增加原子 apply/rollback、状态观测、隔离环境验证与管理通道豁免配置（显式）。
- **BREAKING（行为范围扩展）**：启用系统接管模式后，受保护范围从“显式代理客户端”扩展为“被选中范围的系统流量”。

## Capabilities

### New Capabilities
- `linux-scoped-network-takeover`: Linux 上按 uid/cgroup/fwmark 范围的 TUN/路由/nftables/DNS 重定向接管、特权助手、apply/rollback/status 与 Fail Closed 行为。

### Modified Capabilities
- `traffic-policy-enforcement`: 受保护流量来源扩展到系统接管捕获的流量；接管规则应用失败/失效时必须 Fail Closed。
- `controlled-dns-forwarding`: 增加 D1 53 重定向接入与 DoT/外发 DNS 阻断要求（仅选中范围）。
- `config-observability-baseline`: 增加接管模式配置校验、显式启用确认、apply/rollback/status 可观测字段与敏感信息约束。

## Impact

- **代码（预期）**：新 `src/net/` 或 `src/takeover/`、特权助手二进制/子命令、`src/dns`、`src/app`、`src/config`、`src/observability`、部署/测试脚本。
- **系统权限**：需要 `CAP_NET_ADMIN`（限助手）；修改 TUN/路由/nftables/DNS 重定向规则。**必须显式确认、最小权限、原子回滚、隔离环境测试**。
- **安全/隐私影响**：正向减少旁路；风险是误配置导致断网/管理通道中断。Fail Closed 优先。
- **依赖**：Linux nftables/TUN/系统权限；可能引入 netlink/nftables 交互依赖（需评估）。
- **残余风险**：非选中范围仍可旁路；DoH/非 53 DNS 需阻断或后续覆盖；不承诺匿名；上游/系统仍可见元数据。
