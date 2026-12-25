# Spec Delta

## MODIFIED Requirements

### Requirement: 受控上游 DNS 转发
系统 MUST 仅将 DNS 请求转发到配置中明确允许的上游 DNS。系统 MUST NOT 在上游失败、超时或策略不匹配时静默回退到未经批准的解析器。对于受保护的域名连接，系统 MUST 使用受控 DNS 解析结果建立后续上游连接，且 MUST NOT 将同一目标域名交由出口上游再次解析。

#### Scenario: 正常 DNS 转发
- **WHEN** 已授权会话请求解析一个允许的域名且配置上游 DNS 可用
- **THEN** 系统通过配置上游完成解析并返回结果

#### Scenario: 上游 DNS 超时
- **WHEN** DNS 上游在配置超时内无响应
- **THEN** 系统返回 DNS 解析失败并不回退到系统默认解析器

#### Scenario: 域名连接使用受控解析结果
- **WHEN** 已授权 subject 的 CONNECT 目标为域名且受控 DNS 返回可用地址
- **THEN** 系统使用该受控解析结果建立受控上游连接并且不触发上游二次域名解析

#### Scenario: IPv6-only 域名使用 AAAA 结果
- **WHEN** 受控 DNS 未返回可用 A 记录但返回可用 AAAA 记录
- **THEN** 系统使用该 AAAA 地址建立受控上游连接并不回退到未受控解析器

### Requirement: DNS 失败阻断依赖解析的连接
当受保护连接依赖 DNS 解析结果时，解析失败、超时、无可用受支持地址或被策略拒绝 MUST 导致该连接建立被阻断。系统 MUST NOT 使用不可信的过期结果继续建立受保护连接，除非未来 spec 明确允许。

#### Scenario: 解析失败后建立连接
- **WHEN** 客户端发起需要域名解析的 CONNECT 请求且 DNS 解析失败
- **THEN** 系统不建立目标上游连接并返回明确失败

#### Scenario: 无可用受支持地址
- **WHEN** 受控 DNS 返回的结果不包含当前保护路径可安全使用的地址
- **THEN** 系统阻断该连接并返回明确失败，不回退到上游域名解析

#### Scenario: AAAA 结果不可用且无 A 回退
- **WHEN** 域名仅有不可用 AAAA 结果且无可用 A 结果
- **THEN** 系统阻断该连接并不直连
