# config-observability-baseline Specification

## Purpose

为 trustLens 提供安全默认配置与最小化可观测性基线，保证 MVP 可配置、可诊断且不泄露敏感数据。

## Requirements

### Requirement: 配置加载与安全校验
系统 MUST 在启动前加载并校验 TOML 配置。配置非法、缺失必填项、监听地址不安全或上游/DNS 策略不完整时，系统 MUST 拒绝进入可转发状态。

#### Scenario: 配置缺失必填上游
- **WHEN** 配置缺少 M1 要求的受控上游出口定义
- **THEN** 系统启动失败并输出不含敏感值的明确错误

#### Scenario: 默认安全监听
- **WHEN** 用户未配置监听地址
- **THEN** 系统使用本地回环默认监听地址

### Requirement: 日志与错误最小化
系统 MUST 使用结构化日志白名单字段记录运行状态。日志与错误信息 MUST NOT 包含密码、token、Cookie、Authorization、请求正文、完整 URL 或完整 DNS 查询历史。

#### Scenario: 认证失败日志
- **WHEN** 客户端认证失败
- **THEN** 系统记录失败类别与必要上下文，但不记录原始凭据

#### Scenario: DNS 请求日志
- **WHEN** 系统处理 DNS 请求
- **THEN** 日志仅记录必要的策略/结果元数据，不记录完整查询历史明细
