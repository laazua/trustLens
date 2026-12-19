# Design

## Context

见 `proposal.md`（Why）。基线 `mvp-user-proxy-baseline` 已实现核心模块与测试，但主程序无长期运行循环，部分已规定约束未在运行路径强制，DNS 链路未完整接入。M1 仍是用户态代理，不接管系统网络。

## Goals / Non-Goals

**Goals:**
- 让 M1 以单进程可运行（监听 SOCKS5 + DNS，优雅关闭）。
- 把已规定的超时/并发/Fail Closed/DNS 不回退约束落实到运行路径。
- 消除已知“声明了但没接线”的缺口，并补齐验收证据。

**Non-Goals:**
- 不引入 TUN/路由/防火墙/系统 DNS 接管。
- 不新增上游类型（仍单一 SOCKS5 上游）。
- 不做多租户/管理 API/热更新。

## Decisions

### D1: 单进程 Tokio 运行时，显式任务生命周期
- **选择**：`main` 加载配置 -> 初始化日志 -> 构建 Auth/Policy/Upstream/DnsForwarder/Pool -> `tokio::select!` 运行 SOCKS5 accept 循环与 DNS UDP 服务，监听 Ctrl-C 优雅退出。
- **原因**：与 M1 单进程模型一致；便于测试与后续接系统网络 helper。
- **备选**：多进程/服务管理器。放弃：超出 M1。

### D2: 入站限流与超时在边界强制
- **选择**：accept 后用 `Semaphore` 限制并发；握手/请求读取用 `timeout(handshake_timeout)`；上游连接用 `connect_timeout`（已有）；转发空闲用 `idle_timeout` 包装 relay。
- **原因**：满足 spec 与资源上限；失败时关闭连接并记录原因码（不含敏感信息）。

### D3: DNS 解析接入连接路径
- **选择**：当目标为域名且需要本地受控解析时，先 `resolve_with_cache()`；成功可将解析结果用于策略/连接决策（或保留域名给上游但已完成受控校验路径——以实现时最小风险为准）；失败直接阻断 CONNECT，不回退系统 DNS。
- **原因**：落实“DNS 失败阻断依赖解析的连接”与“无静默回退”。
- **备选**：仅提供独立 DNS 服务不接入代理。放弃：缺口仍在。

### D4: DNS TCP 最小支持
- **选择**：补 UDP 为主、TCP 最小监听（长度前缀）复用同一 forward 逻辑；若实现成本超出当前 change，至少明确记录并单独任务。
- **原因**：proposal/spec 文本已提 UDP/TCP；MVP 优先 UDP。

### D5: 验证与清理
- **选择**：移除临时 `#[allow(dead_code)]`，只保留确有必要的窄范围允许并注释原因；增加敏感信息回归测试；`cargo audit` 在工具可用时执行并记录结果。

## Risks / Trade-offs

- [DNS 接线路径改变目标处理] → 以测试固定：域名目标失败阻断、成功不回退；保留上游 SOCKS5 域名能力作为兼容选项由任务明确。
- [优雅关闭导致 in-flight 连接中断] → 停止接收新连接，等待短超时后退出；记录关闭状态。
- [cargo audit 环境缺失] → 记录为未执行/待环境，不谎报通过。

## Migration Plan

- 无持久化数据迁移。更新示例配置与 README 运行说明。
- 回滚：停止进程即可（用户态，无系统网络改动）。

## Open Questions

- 域名目标在“本地受控 DNS 解析”与“上游 SOCKS5 远端解析”之间的最终默认策略（M1 推荐：本地受控解析失败即阻断；是否仍向上游传域名由实现任务定稿并测试）。
