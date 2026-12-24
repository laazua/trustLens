# subject-session-isolation Specification

## Purpose

为 trustLens 提供 subject 认证与会话隔离能力，防止未授权转发并降低跨主体状态关联风险。

## Requirements

### Requirement: Subject 静态凭据认证
系统 MUST 在允许代理转发前验证 subject 凭据。凭据来源 MUST 来自受控配置；客户端未提供有效凭据时系统 MUST 拒绝请求。系统 MUST NOT 将客户端自声明身份直接视为已认证 subject。

#### Scenario: 有效凭据
- **WHEN** 客户端使用配置中存在的有效静态凭据完成认证
- **THEN** 系统建立已认证 subject 上下文并允许进入策略判定

#### Scenario: 无效凭据
- **WHEN** 客户端提供缺失、错误或格式非法的凭据
- **THEN** 系统拒绝该请求且不建立上游连接

### Requirement: 会话绑定与隔离键
系统 MUST 为每个已授权连接创建绑定 subject 的 session，并为 session 分配不透明标识。所有可复用或可关联状态 MUST 至少按 `subject` 或 `session` 隔离键分区，隔离范围至少包括 DNS 缓存、上游连接上下文、策略上下文和临时认证状态。代理路径中的 DNS 解析结果 MUST 仅对同一隔离键可见。

#### Scenario: 不同 subject 的缓存不可复用
- **WHEN** subject A 与 subject B 先后请求相同目标域名
- **THEN** 系统不得将 subject A 的 DNS 缓存或连接上下文作为 subject B 的已验证结果复用

#### Scenario: 代理 DNS 解析绑定 subject
- **WHEN** 已认证 subject 的域名 CONNECT 请求触发受控 DNS 解析
- **THEN** 系统仅使用该 subject 隔离分区内的缓存条目参与解析与连接决策

### Requirement: 会话结束清理
系统 MUST 在会话结束、超时或失败时清理该会话的临时内存状态。系统 MUST NOT 在 M1 持久化请求正文、完整 URL、完整 DNS 历史或认证凭据。

#### Scenario: 会话异常断开
- **WHEN** 客户端连接在转发中异常断开
- **THEN** 系统释放该会话占用的临时资源并不泄露其他会话状态
