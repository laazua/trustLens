# M2 2A takeover 隔离 netns 验收记录（2026-12-26）

## 环境
- 主机：Linux，本地工作区 `/opt/codes/trustLens`
- 工具：`unshare`/`ip`/`nft` 可用；执行用户 uid=1000（非 root）
- 方式：隔离 netns（不修改宿主机网络）

## 执行命令与结果

### 1) takeover 规则/契约 netns 验收
命令：`bash tests/sandbox/takeover_netns_test.sh`

结果：PASS
- OK: nft rules applied (D1 redirect, DoT block, uid selector, ssh exemption)
- OK: rollback removed table
- OK: nft dry-check
- OK: status visible
- OK: tun+fwmark route in netns
- OK: helper contract (status/rollback no-op, apply refused)

### 2) helper 显式授权 apply/rollback netns 验收
命令：`bash tests/sandbox/takeover_apply_rollback_netns_test.sh`

结果：PASS
- OK: apply created tun/route/nft
- OK: rollback cleaned up
- OK: fault injection rolled back

### 3) 自动化回归（代码级）
命令：`cargo test --workspace`

结果：PASS（94 passed, 0 failed）
- 覆盖：配置校验、helper 契约、takeover ready、dataplane 包分类/UDP 非53 阻断分类、策略拒绝不建上游连接、Blocked 状态 Fail Closed。

## 结论（已验证）
- 隔离 netns 内：nft D1 重定向/DoT 阻断/selector/SSH 豁免规则可应用与回滚。
- 隔离 netns 内：helper 未授权 apply 被拒绝；显式授权（`TRUSTLENS_TAKEOVER_EXEC=authorized`）下 apply/rollback 可执行，故障注入可回滚清理。
- 代码级：takeover 启用时数据面未就绪保持阻断语义；UDP 非53/不支持流量走阻断分类；策略拒绝不触发上游连接。

## 未验证（限制）
- 未在真实宿主机执行 apply/rollback（按安全约束未执行）。
- 未做真实 TUN 端到端流量转发验收（需要特权环境+真实客户端/上游流量编排）。
- 未做真实 SSH 端到端豁免验证（仅规则层/脚本层）。
- 未做 uid 进程级真实流量命中验证。
- 未验证全量 UDP/QUIC；无匿名/不可追踪承诺。

## 风险
- 2A TCP 中继为 MVP：上游连接在 poll 循环内同步执行（已在代码标注 shortcut），高并发新流可能受限。
- dataplane 计数器未接入 `/status` JSON（观测面不完整）。
