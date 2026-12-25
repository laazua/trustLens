# runtime-observability-surface Specification

## Purpose

为 trustLens 提供最小、可验证、低泄露风险的运行状态观测面，用于判断健康、就绪与 Fail Closed 状态。

## Requirements

### Requirement: 本地健康与就绪观测
系统 MUST 提供本地回环的 health 与 ready 观测接口。ready MUST 仅在保护路径可安全转发时为就绪。

#### Scenario: 服务可转发
- **WHEN** 配置有效且关键依赖满足保护条件
- **THEN** health 返回健康且 ready 返回就绪

#### Scenario: Fail Closed 状态
- **WHEN** 系统处于 init、degraded、blocked 或 shutdown
- **THEN** ready 返回未就绪且不宣称可安全转发

### Requirement: 最小状态面
系统 MUST 提供最小状态信息（状态、原因码、基础计数）用于诊断。状态面 MUST NOT 暴露凭据、完整 URL、完整 DNS 历史或请求正文。

#### Scenario: 状态查询
- **WHEN** 授权的本地调用方查询状态
- **THEN** 系统返回白名单字段的状态摘要

#### Scenario: 拒绝敏感字段
- **WHEN** 状态面序列化运行信息
- **THEN** 输出不包含密码、token、cookie、authorization 或完整查询载荷
