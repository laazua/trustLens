# Spec Delta

## MODIFIED Requirements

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
