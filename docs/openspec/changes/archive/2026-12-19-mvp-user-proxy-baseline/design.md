# Design

## Context

当前仓库无运行时代码（见 proposal.md - Why）。M1 需要在用户态落地最小可验证闭环：SOCKS5 入站 -> subject 认证/会话 -> 策略判定 -> 受控上游/DNS -> Fail Closed。约束来自 `AGENTS.md` 与 `docs/architecture.md`：不接管系统网络、不做 TLS MITM、不引入开放代理、默认最小化数据。

## Goals / Non-Goals

**Goals:**
- 用单进程、非特权用户态进程验证核心安全不变量（授权、隔离、Fail Closed、DNS 受控）。
- 定义清晰模块边界，使 M2（TUN/路由/系统 DNS）可作为后续 change 增量接入。
- 让每个关键行为都有自动化测试点（含负向场景）。

**Non-Goals:**
- 不实现系统级透明代理、TUN、防火墙、系统 DNS 接管。
- 不实现多上游编排、WireGuard、UDP ASSOCIATE、HTTP CONNECT。
- 不实现管理 API、热更新、多租户控制面。

## Decisions

### D1: 单进程模块化，策略与 IO 分离
- **选择**：一个二进制内按模块拆分：`config`（加载校验）、`identity/session`（subject+session）、`policy`（纯判定）、`proxy`（SOCKS5）、`dns`（转发器）、`transport`（上游出口抽象）、`observability`。
- **原因**：M1 范围小，先保证可测与边界清晰；避免过早多进程 IPC。
- **备选**：一开始拆控制面/数据面进程。放弃原因：M1 无系统特权操作，复杂度不偿还。

### D2: 入站仅 SOCKS5 TCP CONNECT
- **选择**：实现 SOCKS5 握手（无认证/用户名密码子协商按配置）+ CONNECT 命令；其他命令返回不支持。
- **原因**：覆盖主流 TCP 代理场景，协议边界清楚。
- **备选**：HTTP CONNECT。放弃原因：本次拍板选择 SOCKS5。

### D3: Subject/Session 模型
- **选择**：`SubjectId`（配置定义的稳定标识）与 `SessionId`（随机不透明）为不同类型；认证成功后创建 `SessionContext{session_id, subject_id, policy_scope, created_at}`。
- **隔离键**：默认 `subject` 作为 DNS 缓存/上游连接池分区键；session 用于日志关联与生命周期清理。复用连接池仅允许同 subject + 同目标 + 同上游 + 同安全属性。
- **原因**：满足“跨主体不复用”同时保留可控复用；避免把客户端输入当身份。

### D4: Fail Closed 状态机
- **选择**：显式状态 `init -> policy_ready -> up`；异常进入 `degraded/blocked`；关闭进入 `shutdown`。
  - 配置/策略加载失败：`blocked`（不监听转发或拒绝所有请求）。
  - 上游健康检查失败或请求时上游不可用：拒绝该请求；连续失败可标记 `degraded/blocked`（阈值由配置定义，默认保守）。
  - DNS 上游不可用：DNS 请求失败；依赖 DNS 的 CONNECT 请求阻断。
- **原因**：把“不可用即阻断”变成可测试状态转换。

### D5: 上游与 DNS 路径
- **选择**：M1 只有一个受控上游出口（`upstream_proxy` 配置）。代理转发与 DNS 转发都必须使用受控路径；DNS 转发器监听本地回环，向配置 DNS upstream 转发（UDP/TCP，具体协议由实现选择并在代码/测试中固定）。
- **原因**：验证“无静默回退/无直连”。
- **备选**：允许 direct。放弃原因：本次拍板不允许。

### D6: 配置与日志
- **选择**：TOML 强类型配置，启动时校验（地址、端口、凭据非空、上游/DNS 必填、超时/限额范围）。日志使用 `tracing` 字段白名单；错误码/类别面向诊断，敏感值不进入 message/field。
- **原因**：满足最小化与可审计。

## Risks / Trade-offs

- [M1 不接管系统 DNS/路由] → 明确文档与日志边界；仅代理显式配置了 SOCKS5 的客户端流量受保护。
- [单一上游出口可用性不足] → Fail Closed 优先安全；后续 change 引入多上游/健康策略。
- [DNS over plain UDP/TCP 仍可被网络观察者看到元数据] → 文档残余风险；后续评估 DoT/DoH/隧道内 DNS。
- [静态凭据轮换不便] → M1 限定范围；后续 change 设计凭据轮换/管理面。
- [连接池复用可能引入关联] → 默认按 subject 分区，保守上限与超时；用并发测试验证无跨 subject 复用。

## Migration Plan

- 无现存运行时，无数据迁移。
- 部署步骤（未来实现后）：提供示例配置（虚构值）-> 本地回环启动 -> 客户端配置 SOCKS5 -> 验证健康/日志/阻断行为。
- 回滚：停止进程；不修改系统网络，无系统级回滚负担。

## Open Questions

- SOCKS5 用户名密码与静态 token 的最终字段格式（二选一或都支持）在实现 change 中按配置 schema spec 定稿；不影响本 change 的安全不变量。
- DNS 上游传输协议（UDP/TCP）默认值在实现前以兼容性测试确定；必须保持“仅受控上游、无回退”。
