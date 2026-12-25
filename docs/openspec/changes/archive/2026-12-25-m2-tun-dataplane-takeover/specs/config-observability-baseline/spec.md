# Spec Delta

## MODIFIED Requirements

### Requirement: 系统接管配置校验
系统 MUST 在启用接管模式前校验范围选择器、豁免项、TUN/路由/nftables/DNS 重定向参数、TUN 数据面参数与特权助手配置。配置不完整、冲突或不安全时，系统 MUST 拒绝 apply 或拒绝进入可转发状态。

#### Scenario: 缺失范围选择器
- **WHEN** 接管模式启用但未配置任何 uid/cgroup/fwmark 选择器
- **THEN** 系统拒绝 apply 并返回明确错误

#### Scenario: 管理豁免冲突
- **WHEN** 配置的豁免规则与接管规则冲突导致语义不明确
- **THEN** 系统拒绝 apply 并不修改宿主机网络

#### Scenario: TUN 数据面参数非法
- **WHEN** takeover 启用但 TUN 设备名、地址、MTU 或数据面参数非法
- **THEN** 系统拒绝启动或拒绝 apply，并不进入可宣称安全转发的状态

### Requirement: 接管动作可观测
系统 MUST 记录 apply/rollback/status 的结果、原因码与最小必要上下文。日志 MUST NOT 包含敏感凭据或完整流量载荷。

#### Scenario: apply 成功
- **WHEN** 管理员执行 apply 且规则生效
- **THEN** 系统记录成功状态、受影响范围摘要与回滚句柄标识

#### Scenario: rollback 失败
- **WHEN** rollback 执行失败
- **THEN** 系统记录失败原因码并保持明确的阻断/告警状态

#### Scenario: 数据面阻断原因可观测
- **WHEN** TUN 数据面因不支持协议或依赖失效阻断流量
- **THEN** 系统记录原因码与最小必要元数据，不记录敏感载荷
