# config-observability-baseline Specification

## Purpose

为 trustLens 提供安全默认配置与最小化可观测性基线，保证 MVP 可配置、可诊断且不泄露敏感数据。

## Requirements

### Requirement: 配置加载与安全校验
系统 MUST 在启动前加载并校验 TOML 配置。配置非法、缺失必填项、监听地址不安全或上游/DNS 策略不完整时，系统 MUST 拒绝进入可转发状态。系统启动时 MUST 输出不含敏感值的边界告警，说明当前仅保护显式代理流量且未接管系统网络。若启用观测端点，系统 MUST 默认仅监听本地回环并拒绝不安全的非回环暴露配置，除非显式允许。

#### Scenario: 配置缺失必填上游
- **WHEN** 配置缺少 M1 要求的受控上游出口定义
- **THEN** 系统启动失败并输出不含敏感值的明确错误

#### Scenario: 默认安全监听
- **WHEN** 用户未配置监听地址
- **THEN** 系统使用本地回环默认监听地址

#### Scenario: 启动边界告警
- **WHEN** 系统以有效配置启动
- **THEN** 系统输出说明“仅保护显式代理流量、未接管系统路由/防火墙/DNS”的最小化告警信息

#### Scenario: 观测端点非回环暴露
- **WHEN** 配置将观测端点绑定到非回环地址且未显式允许
- **THEN** 系统拒绝启动或拒绝启用该端点

### Requirement: 日志与错误最小化
系统 MUST 使用结构化日志白名单字段记录运行状态。日志与错误信息 MUST NOT 包含密码、token、Cookie、Authorization、请求正文、完整 URL 或完整 DNS 查询历史。拒绝/阻断原因 MUST 可观测但不得暴露敏感载荷。

#### Scenario: 认证失败日志
- **WHEN** 客户端认证失败
- **THEN** 系统记录失败类别与必要上下文，但不记录原始凭据

#### Scenario: DNS 请求日志
- **WHEN** 系统处理 DNS 请求
- **THEN** 日志仅记录必要的策略/结果元数据，不记录完整查询历史明细

#### Scenario: 域名解析阻断日志
- **WHEN** 域名目标因受控 DNS 失败而被阻断
- **THEN** 系统记录阻断原因与不透明会话/主体标识，不记录凭据或请求正文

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
