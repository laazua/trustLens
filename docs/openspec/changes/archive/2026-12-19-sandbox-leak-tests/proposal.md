# Proposal

## Why

当前 52 个测试覆盖了单元/集成逻辑，但缺少“有路由对照拓扑”下的沙箱泄漏测试，无法证明 M1 在可直连环境中不会绕过受控上游/DNS。需要可重复的隔离网络环境测试来验证 Fail Closed 与无旁路。

## What Changes

- 新增基于 Linux user/net namespace（`unshare -rn`/`ip netns`）的沙箱泄漏测试脚本与说明。
- 构建最小拓扑：client/proxy/egress/internet 命名空间 + veth，明确哪些路径应可达/不可达。
- 覆盖场景：上游可用时仅经受控上游；上游/DNS 不可用时阻断且无直连；DNS 查询不回退到系统/外部解析器；IPv4 直连旁路被阻断（IPv6 作为后续扩展）。
- 将测试纳入手工验收与可选 CI（需 netns 能力）。

## Capabilities

### New Capabilities
<!-- none (skip_specs: true) -->

### Modified Capabilities
<!-- none (skip_specs: true). No spec-level runtime behavior change; this change adds verification infrastructure. -->

## Impact

- **受影响代码/文件**：`tests/sandbox/`（新脚本）、`docs/testing/mvp-acceptance.md`、可能的 `Makefile`/CI job（可选）。
- **系统/权限**：需要 Linux user namespace/netns 能力；不修改宿主机网络配置；不需要 root（优先 `unshare -rn`）。
- **安全/隐私影响**：提升泄漏回归检测能力；测试使用虚构域名/本地地址，不采集真实用户数据。
- **风险**：拓扑设计不当会产生“假通过”（环境本身不可达而非代理阻断）；脚本需包含对照断言。
