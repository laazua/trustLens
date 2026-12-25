# Spec Delta

## MODIFIED Requirements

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
