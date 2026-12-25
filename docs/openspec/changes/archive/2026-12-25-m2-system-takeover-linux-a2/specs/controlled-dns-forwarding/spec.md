# Spec Delta

## ADDED Requirements

### Requirement: 选中范围 DNS 重定向
当系统接管模式启用时，系统 MUST 将选中范围的 UDP/TCP 53 DNS 请求重定向到 trustlens 本地受控 DNS。系统 MUST NOT 修改系统 DNS 配置文件作为首版接管机制。

#### Scenario: 选中范围 DNS 被重定向
- **WHEN** 选中范围进程发出 UDP 或 TCP 53 DNS 请求
- **THEN** 请求被重定向到 trustlens 本地受控 DNS 并按受控上游解析策略处理

#### Scenario: 未选中范围 DNS 不受影响
- **WHEN** 未选中范围进程发出 DNS 请求
- **THEN** 系统不对其应用该重定向规则

### Requirement: 非受控 DNS 出口阻断
当系统接管模式启用时，选中范围内发往受控路径外的 DNS 流量（包括 DoT 853 与其他外发 DNS 端口）MUST 被阻断，除非未来 spec 明确允许。

#### Scenario: DoT 请求被阻断
- **WHEN** 选中范围进程尝试通过 853 端口发起 DNS over TLS
- **THEN** 系统阻断该连接并记录不含敏感载荷的原因码
