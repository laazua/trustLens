# Tasks

## 1. 配置与依赖

- [x] 1.1 在 `src/config/mod.rs` 扩展 `[takeover]`：增加 `tun_name`/`tun_cidr`/`tun_mtu`/`tun_route_table`/`tun_fwmark`/`subject` 等数据面字段与默认值校验；补单测覆盖非法 CIDR/MTU/空 subject/冲突参数（`cargo test --workspace config`）。
- [x] 1.2 评估并添加 TUN+用户态 TCP 栈依赖（候选 `smoltcp`，Linux TUN 设备 crate 按实现选择）；记录许可证/维护风险在变更说明中，`cargo metadata`/`cargo test --workspace` 可通过。

## 2. 控制面真实执行（P1）

- [x] 2.1 在 `src/takeover/` 实现 helper 真实 `apply/rollback/status` 执行路径（显式授权入口）：校验契约->渲染->nft dry-run->应用 TUN/路由/nft->验证->提交状态，失败自动回滚；补单测覆盖非法动作/校验失败不执行命令（`cargo test --workspace takeover`）。
- [x] 2.2 增加 netns 集成脚本验证真实 apply/rollback（含故障注入回滚、状态输出），脚本仅在隔离 netns 运行；验证 `tests/sandbox/takeover_netns_test.sh`（或新脚本）PASS。

## 3. TUN 数据面（2A TCP+DNS）

- [x] 3.1 在 `src/takeover/` 实现 TUN 设备读取与 IPv4/TCP 流提取（用户态网络栈），为每条新 TCP 流建立受控会话并映射到 takeover subject；补单测覆盖非 TCP/畸形包丢弃不 panic（`cargo test --workspace takeover`）。
- [x] 3.2 将 TCP 流桥接到现有策略判定+受控 DNS 解析+单一 SOCKS5 上游链路（复用 `policy`/`dns`/`transport`），策略拒绝或上游/DNS 失败时 Fail Closed；补集成测试验证允许流可转发、拒绝流无上游连接。
- [x] 3.3 实现 UDP 非 53/不支持协议阻断与原因码计数；补测试验证 UDP 非 53 不产生上游连接/不直连（负向测试）。

## 4. 状态接线与可观测

- [x] 4.1 在 `src/app/`/`src/observability/` 接入 takeover+dataplane 就绪状态：未就绪时 `ready=false` 且拒绝新转发/宣称阻断；补测试验证数据面失效触发 Fail Closed。
- [x] 4.2 补充结构化日志/原因码（apply/rollback/status/dataplane drop）并确保不含敏感载荷；补单测验证白名单字段。

## 5. 文档与验收

- [x] 5.1 更新 `README.md`、`config.example.toml`、`docs/testing/mvp-acceptance.md`：说明 2A 范围（TCP+DNS，UDP 非 53 阻断）、显式授权执行、隔离环境验收、无匿名承诺；按文档命令可执行。
- [x] 5.2 运行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features -- -D warnings`、`cargo test --workspace`，并在隔离 netns/VM 记录 apply/rollback/泄漏/SSH 豁免证据（宿主机执行需显式确认）。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "m2-tun-dataplane-takeover"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "m2-tun-dataplane-takeover"` / `openspec list --json`.
