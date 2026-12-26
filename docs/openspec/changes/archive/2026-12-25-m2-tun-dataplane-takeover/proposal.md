# Proposal

## Why

M2 takeover 当前只有控制面骨架（配置校验、helper 契约、nft/TUN/路由规则生成与 netns 规则测试），但 helper 的 apply/rollback 仍默认拒绝，且没有 TUN 数据面把选中流量真正转入 trustLens 受控链路。结果是“系统接管”无法形成可用闭环，选中范围流量要么无法被真实接管执行，要么即使导入 TUN 也缺少可验证的转发路径。

## What Changes

- 实现 Linux takeover 控制面真实执行路径（P1）：`trustlens-helper` 在显式确认/隔离执行路径下执行白名单 `apply/rollback/status`（TUN 创建/地址/路由/fwmark/nft 规则），保持默认不自动修改宿主机网络；失败自动回滚，禁止半应用状态。
- 实现 TUN 数据面 MVP（2A + D-a）：读取 TUN IPv4 TCP 流量，通过用户态网络栈（候选：`smoltcp`）建立流会话，并桥接到现有受控策略/DNS/单一 SOCKS5 上游链路；DNS 仍走 D1（53 重定向到本地受控 DNS）。
- 选中范围内 UDP（非 53）/其他不支持 L4 协议默认阻断（Fail Closed），并记录原因码；不承诺 UDP/QUIC 全量支持。
- 将接管状态与数据面就绪状态接入现有 `ProtectionState`/观测计数：TUN/规则/数据面不可用时不宣称可安全转发，选中范围新流量阻断。
- 补充隔离 netns/VM 验收脚本与证据（apply/rollback/泄漏/SSH 豁免/Fail Closed），不在未确认宿主机上自动执行。
- **BREAKING（运维行为）**：启用 takeover 且显式 apply 后，选中范围 TCP/DNS 将被强制接管；不支持流量被阻断（Fail Closed）。

## Capabilities

### New Capabilities
- `tun-traffic-dataplane`: Linux TUN 数据面能力（MVP：TCP + D1 DNS），负责将选中流量从 TUN 安全桥接到受控策略/上游链路，并对不支持流量执行 Fail Closed。

### Modified Capabilities
- `linux-scoped-network-takeover`: 从“契约/骨架”补齐为可在显式授权下真实执行的 apply/rollback/status 控制面，并与数据面就绪状态联动。
- `traffic-policy-enforcement`: 被 TUN 捕获的 TCP 流必须经过同一默认拒绝/显式放行/Fail Closed/受控上游约束。
- `config-observability-baseline`: 增加 TUN 数据面/真实执行所需配置校验与最小可观测字段（原因码/状态），保持敏感信息最小化。

## Impact

- 代码（预期）：`src/takeover/`（helper 执行、状态机、TUN 设备/数据面）、`src/app/`（生命周期/就绪接线）、`src/proxy`/`src/transport`/`src/policy`/`src/dns`（复用受控链路）、`src/config/`、`src/observability/`、测试/脚本。
- 依赖：预计新增 Linux TUN/用户态网络栈依赖（候选 `smoltcp`，需评估维护/许可证/安全/体积）；仍基于 Tokio。
- 权限/系统变更（需显式确认）：CAP_NET_ADMIN（限 helper）、创建 TUN、修改路由/fwmark/nftables；必须原子回滚、隔离环境验证、默认不自动执行。
- 安全/隐私：正向收敛旁路；风险包括误阻断管理流量、TUN/规则不一致导致断网、数据面 bug 导致泄漏或拒绝服务。默认 Fail Closed。
- 残余风险：仅 TCP+DNS（53）MVP；UDP/QUIC 非 53 默认阻断；无匿名承诺；上游/ISP 仍可见必要元数据；真实宿主机行为需单独授权验证。
