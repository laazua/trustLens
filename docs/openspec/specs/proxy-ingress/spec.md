# proxy-ingress Specification

## Purpose

为 trustLens 提供受控的本地 SOCKS5 TCP CONNECT 入站代理能力，使客户端流量进入统一策略与隔离边界。

## Requirements

### Requirement: SOCKS5 TCP CONNECT 本地入站
系统 MUST 提供 SOCKS5 代理入站，并且在 M1 仅支持 TCP CONNECT 命令。系统 MUST 默认仅监听本地回环地址；只有在显式配置允许时才 MAY 监听非回环地址。M1 仅保护被客户端显式配置到该代理的流量。

#### Scenario: 回环地址上的合法 CONNECT 请求
- **WHEN** 已授权客户端连接到默认回环监听地址并发送合法的 SOCKS5 TCP CONNECT 请求
- **THEN** 系统接受该请求并进入策略判定与上游连接流程

#### Scenario: 未显式允许时绑定非回环地址
- **WHEN** 配置尝试将入站监听地址设置为非回环地址且未显式启用该暴露
- **THEN** 系统拒绝该配置并不进入可转发状态

#### Scenario: IPv6 目标 CONNECT 请求
- **WHEN** 已授权客户端发送目标为 IPv6 地址的合法 CONNECT 请求
- **THEN** 系统按同一认证、策略、DNS/Fail Closed 规则处理该请求

### Requirement: 拒绝不支持的 SOCKS5 请求
系统 MUST 拒绝畸形、未支持的 SOCKS5 版本、认证方法、命令或地址类型。系统 MUST NOT 因不支持请求而崩溃或绕过后续授权/策略检查；不支持的 UDP/地址族能力 MUST 以明确错误拒绝，不得静默直连。

#### Scenario: 客户端发送 UDP ASSOCIATE
- **WHEN** 客户端发送 SOCKS5 UDP ASSOCIATE 请求
- **THEN** 系统返回不支持的 SOCKS5 错误并关闭该请求对应的转发流程

#### Scenario: 客户端发送不支持的地址类型
- **WHEN** 客户端发送 M1 不支持或无法在受保护路径安全处理的地址类型
- **THEN** 系统返回明确错误并拒绝该请求，不建立任何直连

### Requirement: 入站连接资源限制
系统 MUST 为入站连接设置明确的握手超时、空闲超时和并发上限。达到限制时系统 MUST 拒绝或回收连接，不得出现无界资源消耗。

#### Scenario: 握手超时
- **WHEN** 客户端建立连接后在配置的握手超时内未完成 SOCKS5 握手
- **THEN** 系统关闭该连接并记录不含敏感载荷的错误事件
