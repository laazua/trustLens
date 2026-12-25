# traffic-policy-enforcement Specification

## Purpose

为 trustLens 提供默认拒绝与 Fail Closed 的流量策略执行能力，确保受保护流量不会静默绕过受控出口。

## Requirements

### Requirement: 默认拒绝与显式放行
系统 MUST 对所有转发请求执行策略判定。无匹配允许策略、策略缺失、策略冲突或策略不可判定时，系统 MUST 拒绝请求。

#### Scenario: 无匹配允许策略
- **WHEN** 已认证 subject 请求未被任何允许策略覆盖的目标
- **THEN** 系统拒绝该请求并且不建立上游连接

#### Scenario: 命中显式允许策略
- **WHEN** 已认证 subject 请求命中明确允许策略的目标
- **THEN** 系统允许该请求进入受控上游连接流程

### Requirement: 单一受控上游出口
M1 中受保护流量 MUST 仅通过配置的单一上游出口转发。系统 MUST NOT 在上游未配置、不可用、连接失败、握手失败或超时时回退到直连。对于域名目标，系统 MUST 使用受控 DNS 解析后的地址发起上游连接，不得由上游对原始域名执行二次解析。

#### Scenario: 上游不可用
- **WHEN** 允许策略命中的请求在建立上游连接时遇到上游不可达
- **THEN** 系统阻断该请求并返回明确错误，不发起直连

#### Scenario: 上游配置缺失
- **WHEN** 系统启动或处理请求时发现受保护路径所需上游配置缺失
- **THEN** 系统进入阻断状态或拒绝请求，不进入可静默直连的转发状态

#### Scenario: 域名目标不触发上游二次解析
- **WHEN** 域名目标已通过受控 DNS 获得可用地址并进入上游连接阶段
- **THEN** 系统使用该地址连接配置的上游出口，不把原始域名交给上游再次解析

#### Scenario: IPv6 目标经受控出口
- **WHEN** 允许策略命中的目标为 IPv6 地址或解析结果为 IPv6
- **THEN** 系统通过同一受控上游出口建立连接，失败时阻断而非直连

### Requirement: Fail Closed 状态约束
系统 MUST 将保护路径状态显式建模并接入运行时转发决策。处于 `init`、`degraded`、`blocked`、`shutdown` 状态时，要求受保护的流量 MUST NOT 被转发到直连出口；新转发请求 MUST 被拒绝。在系统接管模式启用时，选中范围内被捕获的流量同样 MUST 遵循该约束。

#### Scenario: 策略引擎不可用
- **WHEN** 策略判定组件在请求时不可用或返回不可判定结果
- **THEN** 系统按 Fail Closed 拒绝请求并记录原因码

#### Scenario: 关键依赖失效
- **WHEN** 受控 DNS 或受控上游等关键依赖在运行中失效导致保护条件不满足
- **THEN** 系统进入 degraded 或 blocked 状态并拒绝新的受保护转发请求

#### Scenario: 接管模式下依赖失效
- **WHEN** 系统接管模式启用且 TUN、路由、nftables、DNS 重定向或 TUN 数据面处于不可用状态
- **THEN** 系统阻断选中范围内的受保护流量并不放行直连
