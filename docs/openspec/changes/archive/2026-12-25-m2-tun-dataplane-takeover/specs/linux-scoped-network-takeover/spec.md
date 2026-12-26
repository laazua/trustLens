# Spec Delta

## MODIFIED Requirements

### Requirement: 最小特权助手
系统 MUST 将特权网络操作隔离在最小特权助手中。助手 MUST 仅执行白名单 `apply`、`rollback`、`status` 动作，且默认不得自动修改宿主机网络。仅在显式授权的执行路径下，助手 MAY 对目标网络命名空间/主机执行已校验的白名单动作。

#### Scenario: 未显式确认不应用规则
- **WHEN** 管理员未执行显式 apply 动作
- **THEN** 系统不修改宿主机路由、nftables、TUN 或 DNS 重定向规则

#### Scenario: 非白名单动作被拒绝
- **WHEN** 调用方请求非白名单动作
- **THEN** 助手拒绝执行并返回明确错误

#### Scenario: 显式授权执行白名单动作
- **WHEN** 管理员在显式授权的执行路径下请求白名单 `apply`、`rollback` 或 `status`
- **THEN** 助手仅执行该白名单动作并返回结构化结果

### Requirement: 接管 Fail Closed
当系统接管模式启用后，选中范围内无法被安全导入受控通道的流量 MUST 被阻断。系统 MUST NOT 因 TUN、路由、nftables、DNS 重定向或数据面异常而放行直连。

#### Scenario: TUN 不可用
- **WHEN** 选中范围流量到达但 TUN 或受控通道不可用
- **THEN** 系统阻断该流量并记录原因码

#### Scenario: 规则失效
- **WHEN** 接管规则校验发现缺失或不一致
- **THEN** 系统进入阻断或触发回滚，不允许直连旁路

#### Scenario: 数据面不可用
- **WHEN** takeover 数据面未就绪或运行中失效
- **THEN** 系统阻断选中范围内依赖该数据面的新流量并不放行直连
