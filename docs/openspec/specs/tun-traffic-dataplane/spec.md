# tun-traffic-dataplane Specification

## Purpose

为 Linux takeover 提供 TUN 数据面能力，使被导入 TUN 的 TCP/DNS 流量可被安全地桥接到 trustLens 受控链路，并对不支持流量执行 Fail Closed。

## Requirements

### Requirement: TUN TCP 流桥接到受控链路
当 takeover 模式启用且数据面就绪时，系统 MUST 将进入 TUN 的选中范围 TCP 流量桥接到现有受控策略判定、受控 DNS 与单一受控上游出口路径。系统 MUST NOT 将该流量静默直连到目标网络。

#### Scenario: 允许的 TCP 流被转发
- **WHEN** 选中范围进程发起的 TCP 连接进入 TUN 且目标命中允许策略
- **THEN** 系统通过受控上游路径建立对应连接并双向转发数据

#### Scenario: 被拒绝的 TCP 流不出站
- **WHEN** 选中范围 TCP 流目标未命中允许策略或策略不可判定
- **THEN** 系统拒绝该流并且不建立直连出站连接

### Requirement: 不支持流量 Fail Closed
在 2A 数据面范围内，系统 MUST 对进入 TUN 的 UDP 非 53 流量及其他不支持的协议流量执行阻断。系统 MUST NOT 为不支持流量创建旁路直连。

#### Scenario: UDP 非 53 被阻断
- **WHEN** 选中范围进程的 UDP 非 53 报文进入 TUN
- **THEN** 系统阻断该流量并记录不含敏感载荷的原因码

#### Scenario: 不支持协议被阻断
- **WHEN** 进入 TUN 的报文属于当前数据面不支持的协议类型
- **THEN** 系统阻断该流量并保持 Fail Closed 状态

### Requirement: DNS 由受控路径处理
进入 TUN 的 DNS 流量 MUST 遵循受控 DNS 与 D1 接管语义。系统 MUST NOT 因数据面启用而绕过受控 DNS 或回退到系统解析器。

#### Scenario: DNS 请求走受控解析
- **WHEN** 选中范围进程的 DNS 请求经接管路径进入 trustLens
- **THEN** 系统按受控 DNS 规则解析并返回结果，不回退未批准解析器

### Requirement: 数据面不可用时阻断
当 TUN 设备、数据面处理器或受控上游依赖不可用时，系统 MUST 将 takeover 数据面视为不可转发状态。选中范围内依赖该数据面的新流量 MUST 被阻断。

#### Scenario: 数据面启动失败
- **WHEN** 管理员启用 takeover 但 TUN 数据面初始化失败
- **THEN** 系统不宣称数据面就绪并阻断选中范围新流量

#### Scenario: 运行中数据面失效
- **WHEN** 数据面运行中发生不可恢复错误
- **THEN** 系统进入阻断或降级阻断状态并拒绝新的受保护转发
