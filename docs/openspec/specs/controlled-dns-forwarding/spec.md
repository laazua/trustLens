# controlled-dns-forwarding Specification

## Purpose

为 trustLens 提供受控 DNS 转发能力：仅通过明确配置的上游解析域名，在失败时阻断而非回退，并按主体隔离缓存以降低 DNS 明文旁路和跨主体关联风险。

## Requirements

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

### Requirement: DNS 缓存隔离
DNS 缓存 MUST 按隔离键分区，分区维度至少包含 subject 或 session。缓存条目 MUST 遵循 TTL 和容量上限，不得无限增长。DNS 监听服务路径 MUST NOT 复用跨主体的代理解析缓存。

#### Scenario: 相同域名的跨主体隔离
- **WHEN** 两个不同 subject 在缓存有效期内查询相同域名
- **THEN** 系统使用各自主体隔离分区的缓存条目，不共享可关联状态

#### Scenario: DNS 监听路径不泄露代理缓存
- **WHEN** 独立 DNS 监听服务收到本地客户端查询且代理路径已存在其他 subject 的缓存条目
- **THEN** 系统不返回或复用其他 subject 的隔离缓存结果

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
