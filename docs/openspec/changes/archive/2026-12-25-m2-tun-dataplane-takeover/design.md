# Design

## Context

见 `proposal.md`（Why）。当前主线已有 M1 SOCKS5+受控 DNS+单一上游+Fail Closed，以及 M2 takeover 骨架（A2/P1/D1）：`src/takeover/` 有配置契约、nft/TUN/路由命令助手、规则渲染和 netns 规则测试；`src/app` 在 `takeover.enabled` 未就绪时 Fail Closed。但 helper `apply` 默认拒绝真实执行，且没有 TUN 数据面（TCP 包进入 TUN 后无用户态转发）。

约束：Linux only；不承诺匿名；Fail Closed；默认不自动改宿主机网络；系统网络变更需显式授权/原子回滚/隔离环境验证；不记录敏感载荷；单一受控 SOCKS5 上游。

## Goals / Non-Goals

**Goals:**
- 在显式授权执行路径下完成 takeover 控制面真实 apply/rollback/status 闭环。
- 2A 数据面可用：选中范围 TCP 流量经 TUN 进入用户态桥接，复用现有策略/DNS/上游链路；DNS 走 D1。
- 不支持流量（UDP 非 53/其他 L4）默认阻断并可观测。
- 数据面/控制面异常时 Fail Closed。

**Non-Goals:**
- 不支持 UDP/QUIC 全量转发。
- 不做全局透明接管（保持 A2 范围选择）。
- 不新增 SOCKS5 上游认证能力（保持现有上游模型；若上游要求认证属单独 change）。
- 不实现 per-user TUN 身份认证（TUN 无 SOCKS5 凭据）。
- 不承诺反 DPI/匿名。

## Decisions

### D1: 2A 数据面范围（TCP + D1 DNS）
- **选择**：仅桥接 TCP；DNS 继续由 D1 53 重定向到本地受控 DNS；UDP 非 53/其他协议在规则与数据面两层阻断。
- **理由**：覆盖主要网页/HTTPS 流量，复杂度可控。
- **备选**：2B TCP+UDP（需 UDP NAT/会话/QUIC 语义，放弃）。

### D2: 用户态网络栈桥接（D-a）
- **选择**：使用用户态网络栈（候选 `smoltcp`，实现前评估许可证/维护/安全）在 TUN 上终止 IP/TCP，再将流字节桥接到现有“策略判定 -> 受控 DNS/上游 SOCKS5”链路。
- **理由**：不依赖内核 TPROXY/复杂 NAT；可在用户态统一执行策略与 Fail Closed。
- **备选**：手写 TCP 状态机（高风险）；接入外部 tun2socks 进程（依赖/控制面复杂，放弃）。

### D3: TUN 流身份映射
- **选择**：TUN 捕获流使用配置声明的 takeover subject（如 `takeover.subject`，默认固定非敏感值）参与日志/会话/DNS 缓存隔离键；不复用 SOCKS5 用户名密码认证。目标放行仍使用现有全局 allowlist。
- **理由**：TUN 无 SOCKS5 认证通道；保持最小变更并避免凭据扩散。
- **备选**：按 uid 动态映射多 subject（可后续扩展）。

### D4: 控制面真实执行与安全门禁
- **选择**：`trustlens-helper` 保持白名单 JSON 契约；仅在显式授权执行路径（受控子命令/参数 + 目标 netns/host 明确标识 + 配置校验通过）执行真实 `apply/rollback/status`。默认路径仍拒绝。apply 顺序：校验->渲染->nft dry-run->应用->验证->提交状态；任一步失败自动 rollback。
- **理由**：满足“真实执行”同时保留最小权限/防误触发。
- **备选**：主进程直接提权执行（拒绝，攻击面大）。

### D5: 就绪与 Fail Closed
- **选择**：新增 takeover/dataplane 就绪检查（规则存在、TUN up、数据面任务存活、上游/DNS 配置有效）。任一失效时 `ready=false`，新流量阻断。
- **理由**：避免“规则已导流但数据面不可用”导致黑洞/旁路不确定性。

## Risks / Trade-offs

- [UDP/QUIC 被阻断影响体验] → 2A 明确文档化；后续单独 change 扩展 UDP。
- [用户态 TCP 栈复杂度/bug] → 限定 TCP MVP、隔离 netns 测试、超时/上限、Fail Closed。
- [宿主机网络误伤] → 默认不执行、显式授权、原子回滚、SSH 豁免配置、先 netns/VM 验证。
- [TUN 无用户认证导致审计粒度粗] → 使用 takeover subject + selector 元数据（不含敏感载荷）。
- [新依赖风险] → 评估 `smoltcp` 维护/许可证/CVE/体积后再引入。

## Migration Plan

- 默认 `takeover.enabled=false`，无行为变化。
- 启用：配置 -> 校验 -> 显式 helper apply（隔离环境先验）-> 启动 trustlens（含 dataplane）-> 验证 -> rollback。
- 回滚：helper rollback 删除 nft/rule/route/tun；服务进入阻断/未就绪状态，不恢复直连旁路。

## Open Questions

- 无（2A/D-a、A2/P1/D1、Linux-only、单一 SOCKS5 上游、全局 allowlist 已确认；subject 映射采用配置声明的 takeover subject 作为本 change 假设并在 tasks 中落地）。
