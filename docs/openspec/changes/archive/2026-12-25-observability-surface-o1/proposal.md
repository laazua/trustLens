# Proposal

## Why

当前仅有 tracing 文本日志，缺少可编程的健康/就绪/状态观测面，运维无法可靠判断服务是否可转发或处于 Fail Closed。需要在不暴露敏感信息和不默认暴露不可信网络的前提下补齐最小观测面。

## What Changes

- 新增本地回环 health/ready/status 观测端点（默认回环、可显式配置；默认关闭或最小暴露策略按配置）。
- 统一结构化日志字段白名单与原因码（认证失败、策略拒绝、DNS 失败、上游失败、状态阻断等）。
- 状态面仅暴露最小必要信息（状态、版本、计数/原因码聚合），不暴露凭据、完整 URL、完整 DNS 历史、请求正文。

## Capabilities

### New Capabilities
- `runtime-observability-surface`: 本地健康/就绪/状态观测与结构化原因码输出。

### Modified Capabilities
- `config-observability-baseline`: 扩展可观测字段/端点配置校验与敏感信息约束。

## Impact

- **代码**：`src/observability/mod.rs`、`src/app/mod.rs`、`src/config/mod.rs`、可能新增 status handler。
- **安全/隐私影响**：仅回环默认；白名单字段；无敏感载荷。
- **风险**：状态端点若误暴露可能泄露运行信息；通过默认回环+显式配置缓解。
