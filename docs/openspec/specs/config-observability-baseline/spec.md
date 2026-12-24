# config-observability-baseline Specification

## Purpose

为 trustLens 提供安全默认配置与最小化可观测性基线，保证 MVP 可配置、可诊断且不泄露敏感数据。

## Requirements

### Requirement: 配置加载与安全校验
系统 MUST 在启动前加载并校验 TOML 配置。配置非法、缺失必填项、监听地址不安全或上游/DNS 策略不完整时，系统 MUST 拒绝进入可转发状态。系统启动时 MUST 输出不含敏感值的边界告警，说明当前仅保护显式配置代理的流量且未接管系统网络。

#### Scenario: 配置缺失必填上游
- **WHEN** 配置缺少 M1 要求的受控上游出口定义
- **THEN** 系统启动失败并输出不含敏感值的明确错误

#### Scenario: 默认安全监听
- **WHEN** 用户未配置监听地址
- **THEN** 系统使用本地回环默认监听地址

#### Scenario: 启动边界告警
- **WHEN** 系统以有效配置启动
- **THEN** 系统输出说明“仅保护显式代理流量、未接管系统路由/防火墙/DNS”的最小化告警信息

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
