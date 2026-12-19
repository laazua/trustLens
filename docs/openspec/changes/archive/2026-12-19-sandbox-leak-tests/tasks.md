# Tasks

## 1. 沙箱拓扑与脚本骨架

- [x] 1.1 新增 `tests/sandbox/leak_test.sh`（或等价 Python）：探测 `unshare -rn`/`ip` 能力，不满足时明确 SKIP；验证脚本在支持环境返回 0/在不支持环境返回约定码。
- [x] 1.2 搭建最小 netns/veth 拓扑（client/proxy/egress）并记录地址/路由；验证对照连通性（client->proxy 可达，client->egress 直连不可达）。

## 2. 泄漏与 Fail Closed 断言

- [x] 2.1 启动 mock DNS + mock upstream + mock 目标服务，配置 trustlens 仅指向受控上游/DNS；验证允许目标经代理成功且命中受控上游计数。
- [x] 2.2 故障注入：上游不可用/DNS 不可用；验证客户端失败且 egress 目标服务连接计数不增加（无直连/无回退）。
- [x] 2.3 旁路检查：在 proxy ns 直接尝试连接 egress 直连目标与外部 DNS；验证失败并记录结果（区分拓扑阻断与代理阻断）。

## 3. 文档与 CI 接入

- [x] 3.1 更新 `docs/testing/mvp-acceptance.md` 增加沙箱泄漏测试命令、前置条件、SKIP 语义；验证文档命令可执行。
- [x] 3.2（可选）在 CI 增加隔离 job（Linux/netns 权限满足时运行）；验证 job 对 SKIP/FAIL/PASS 处理正确。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "sandbox-leak-tests"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "sandbox-leak-tests"` / `openspec list --json` as supported by the installed CLI.
