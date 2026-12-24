# Design

## Context

见 `proposal.md`（Why）。M1 已有 SOCKS5 入站、策略、受控 DNS 转发与 subject/session 基线（见 `docs/openspec/specs/`）。缺口集中在运行路径一致性：DNS 监听未复用隔离缓存、`ProtectionState` 未驱动转发、域名连接在本地解析后仍交给上游 SOCKS5 二次解析。

约束：不做 TUN/路由/防火墙/系统 DNS 接管；Fail Closed；不透传内部身份；日志最小化。

## Goals / Non-Goals

**Goals:**
- 让 Point 1-3 在 M1 用户态边界内可验证地成立。
- R1：受控 DNS 解析结果成为域名连接的实际地址来源。
- 保护状态与关键依赖失败接入运行时决策。
- 为 Point 4(A) 提供可控泄漏面收敛与自动化证据。

**Non-Goals:**
- 不实现 TUN/透明代理/系统级强制接管。
- 不承诺匿名、不可追踪或反指纹。
- 不扩展为多上游、多租户、管理 API。

## Decisions

### D1: R1 域名连接语义（已确认）
- **选择**：`resolve_with_cache()` 成功后，从受控响应中提取受支持地址（优先首个可用 A 记录；AAAA 按同等受控策略处理，若当前连接路径不支持则 Fail Closed），使用该 IP 建立上游 CONNECT；原始域名仅用于策略匹配与最小化日志上下文（不记录完整 URL）。
- **原因**：消除上游二次 DNS 解析，满足“受控 DNS/不回退/一致策略”。
- **备选**：R2 仅门禁、仍传域名给上游。放弃：上游可独立解析，削弱 Point 3/4。

### D2: ProtectionState 运行时接线
- **选择**：启动校验完成且监听就绪后进入 `Up`；DNS/上游关键初始化失败进入 `Blocked`；运行中关键依赖不可用时拒绝新请求（`Degraded/Blocked` 语义按故障范围），关闭时 `Shutdown`。
- **原因**：让 Fail Closed 成为状态机约束而非注释。

### D3: DNS 监听服务隔离
- **选择**：DNS UDP/TCP 监听保持本地受控转发、不回退；不复用代理 subject 缓存。代理路径的解析使用 subject 绑定的 `resolve_with_cache()`。若后续为独立 DNS 监听引入缓存，必须使用独立隔离键且不得跨 subject。
- **原因**：监听服务无 subject 认证上下文，不能错误复用 subject 缓存。

### D4: 不支持能力的显式拒绝
- **选择**：UDP ASSOCIATE、未知命令/地址类型、不可安全处理的 IPv6/解析结果 -> 明确拒绝；不直连、不回退。
- **原因**：Fail Closed 优先于“尽量可用”。

### D5: 验证
- **选择**：单测覆盖 R1 地址选择/失败阻断/状态守卫；集成测试覆盖“上游收到的是 IP CONNECT 而非域名”；沙箱测试覆盖 DNS 失败无泄漏、外部地址不可达对照。
- **原因**：把第四点从声明变成证据。

## Risks / Trade-offs

- [R1 使用 IP 连接丢失上游侧域名] → M1 CONNECT 目标语义由受控解析结果承载；SNI 由客户端 TLS 在隧道内处理，代理不解密。
- [仅 A 记录优先可能影响 IPv6-only 目标] → 明确 Fail Closed 并记录原因；后续 change 再扩展 AAAA。
- [DNS 监听无 subject 认证] → 保持本地监听 + 不共享代理缓存 + 文档边界。
- [状态降级粒度过粗影响可用性] → 优先安全（拒绝新请求），不影响已建立连接的显式清理。

## Migration Plan

- 配置无破坏性字段变更（如新增字段需默认安全）。
- 回滚：回退到上一版本二进制；无系统网络改动。

## Open Questions

- 无（R1 已确认；IPv6-only 目标按 Fail Closed 处理）。
