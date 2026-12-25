# Design

## Context

见 `proposal.md`。当前仅 tracing 日志。M1/M2 需要判断 Fail Closed/就绪。

## Goals / Non-Goals

**Goals:** 本地 health/ready/status、白名单字段、原因码聚合。
**Non-Goals:** Prometheus、管理写接口、远程暴露默认开启、敏感明细。

## Decisions

### D1: 回环只读端点
- **选择**：独立 HTTP listener 默认 `127.0.0.1`，提供 `/healthz` `/readyz` `/status`（JSON 白名单）。
- **原因**：简单、可脚本化。

### D2: 状态来源
- **选择**：复用 `ProtectionState` + 原子计数器（拒绝/失败原因码）。
- **原因**：无新依赖。

### D3: 安全
- **选择**：默认回环；非回环需显式配置；无凭据；字段白名单。
- **原因**：防误暴露。

## Risks / Trade-offs

- [信息泄露] → 白名单+回环默认。
- [端口占用] → 配置可禁用。

## Migration Plan

新增可选配置段，默认安全。
