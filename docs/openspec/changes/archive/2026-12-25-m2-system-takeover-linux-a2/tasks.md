# Tasks

## 1. 配置与特权助手契约

- [x] 1.1 在 `src/config/mod.rs` 增加 `takeover` 配置（enabled/selector/豁免/DNS 重定向参数），默认关闭并做安全校验；补单测覆盖缺失选择器/冲突豁免/非法参数拒绝。
- [x] 1.2 定义特权助手白名单指令 schema（apply/rollback/status）与版本化 JSON 契约；补单测验证非法动作/缺字段被拒绝。
- [x] 1.3 实现 `trustlens-helper`（或等价子命令）最小权限入口，仅执行白名单动作；补测试验证非白名单动作无副作用。

## 2. TUN/路由/nftables 接管与回滚

- [x] 2.1 实现 TUN 创建/绑定与 fwmark 路由导入（选中范围）；补隔离 netns 测试验证选中流量进入 TUN，未选中不受影响。
- [x] 2.2 实现 nftables 规则生成/应用/校验（选中范围 TCP/UDP 导入、直连阻断、loopback/显式豁免）；补测试验证无半应用状态。
- [x] 2.3 实现原子 rollback（删除 table/路由/fwmark/TUN 绑定）与失败自动回滚；补故障注入测试验证 apply 失败后恢复。

## 3. DNS 重定向与 Fail Closed

- [x] 3.1 实现 D1：选中范围 UDP/TCP 53 重定向到本地 trustlens DNS；补 netns 测试验证选中范围 DNS 命中本地监听。
- [x] 3.2 阻断选中范围 DoT/外发 DNS（853/其他）并记录原因码；补负向测试验证无直连 DNS 泄漏。
- [x] 3.3 将接管依赖失效接入 Fail Closed 状态（阻断选中范围新流量，不放行直连）；补测试验证 TUN/nftables 异常时阻断。

## 4. 观测、文档与验证

- [x] 4.1 增加 apply/rollback/status 最小化结构化日志与错误码；补测试验证不含敏感信息。
- [x] 4.2 更新 `README.md`、`docs/testing/mvp-acceptance.md`、示例配置，标注“默认关闭、显式确认、Linux only、可回滚”；验证文档命令可执行。
- [x] 4.3 在隔离 VM/netns 执行接管/泄漏/回滚/SSH 豁免验收脚本并记录证据；运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace`。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "m2-system-takeover-linux-a2"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "m2-system-takeover-linux-a2"` / `openspec list --json`.
