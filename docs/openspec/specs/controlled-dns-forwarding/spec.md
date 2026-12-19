# controlled-dns-forwarding Specification

## Purpose

为 trustLens 提供受控 DNS 转发能力：仅通过明确配置的上游解析域名，在失败时阻断而非回退，并按主体隔离缓存以降低 DNS 明文旁路和跨主体关联风险。

## Requirements

### Requirement: 受控上游 DNS 转发
系统 MUST 仅将 DNS 请求转发到配置中明确允许的上游 DNS。系统 MUST NOT 在上游失败、超时或策略不匹配时静默回退到未经批准的解析器。

#### Scenario: 正常 DNS 转发
- **WHEN** 已授权会话请求解析一个允许的域名且配置上游 DNS 可用
- **THEN** 系统通过配置上游完成解析并返回结果

#### Scenario: 上游 DNS 超时
- **WHEN** DNS 上游在配置超时内无响应
- **THEN** 系统返回 DNS 解析失败并不回退到系统默认解析器

### Requirement: DNS 缓存隔离
DNS 缓存 MUST 按隔离键分区，分区维度至少包含 subject 或 session。缓存条目 MUST 遵循 TTL 和容量上限，不得无限增长。

#### Scenario: 相同域名的跨主体隔离
- **WHEN** 两个不同 subject 在缓存有效期内查询相同域名
- **THEN** 系统使用各自主体隔离分区的缓存条目，不共享可关联状态

### Requirement: DNS 失败阻断依赖解析的连接
当受保护连接依赖 DNS 解析结果时，解析失败、超时或被策略拒绝 MUST 导致该连接建立被阻断。系统 MUST NOT 使用不可信的过期结果继续建立受保护连接，除非未来 spec 明确允许。

#### Scenario: 解析失败后建立连接
- **WHEN** 客户端发起需要域名解析的 CONNECT 请求且 DNS 解析失败
- **THEN** 系统不建立目标上游连接并返回明确失败
