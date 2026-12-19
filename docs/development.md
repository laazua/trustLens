# trustLens 开发流程与工程规范

## 1. 文档目的

本文定义 trustLens 的开发流程、分支管理、代码质量、依赖管理、测试门禁和交付标准。

所有 AI 辅助开发和人工开发均应遵循本文件。

项目级 AI 工作入口以根目录 `AGENTS.md` 为准。

## 2. 开发基本原则

- 以 OpenSpec 作为已确认系统行为的规范来源。
- 以安全和隐私要求作为设计约束。
- 优先实现最小可验证功能。
- 先定义接口和行为，再实现具体模块。
- 不在未确认架构决策时自行扩大功能范围。
- 所有重要行为变更必须具有测试。
- 不得虚报实现进度和测试结果。

### 2.1 当前阶段（文档/启动）

- 仓库当前无 Rust 代码与 Cargo workspace；在首个实现 change 前，优先产出：MVP OpenSpec spec/change、配置 schema、威胁模型/数据清单、最小工程骨架。
- 任何代码实现前，必须先确认对应 spec/change 与验收场景；不得“先写代码后补规范”。
- 涉及 TUN/路由/防火墙/DNS 系统配置的工作，先在隔离环境验证方案，再进入实现。

## 3. 开发技术基线

### 3.1 语言与运行时

- Rust stable；
- Tokio；
- Serde；
- TOML；
- tracing。

### 3.2 网络组件

根据具体 OpenSpec 评估：

- Hyper；
- Axum；
- rustls；
- HTTP CONNECT；
- SOCKS5；
- WireGuard；
- Linux TUN；
- nftables；
- netlink。

### 3.3 DNS

优先评估维护状态良好、适合异步网络服务的 DNS 实现，例如 Hickory DNS。

依赖选型必须检查维护状态、许可证、安全公告、平台兼容性和性能。

以上技术为项目候选基线，不代表全部已经引入。

## 4. 任务开始流程

任何开发任务开始前：

1. 阅读根目录 `AGENTS.md`。
2. 阅读任务涉及的专业文档。
3. 阅读对应 OpenSpec spec。
4. 检查相关 Change。
5. 检查当前 Git 状态。
6. 确认任务范围。
7. 确认验收标准。
8. 判断是否需要创建新的 OpenSpec Change。

不得仅凭 `AGENTS.md` 中的摘要直接实现业务功能。

不得覆盖与当前任务无关的用户改动。

## 5. OpenSpec 驱动开发

以下变更必须先建立 OpenSpec Change：

- 新增功能；
- 删除功能；
- 修改网络行为；
- 修改协议行为；
- 修改身份或会话模型；
- 修改安全策略；
- 修改配置格式；
- 修改 API；
- 修改日志和数据保留；
- 修改部署和系统网络行为。

建议流程：

```text
需求确认
   |
   v
OpenSpec Change
   |
   v
技术方案与风险审查
   |
   v
任务拆分
   |
   v
编码实现
   |
   v
单元测试
   |
   v
集成测试
   |
   v
安全与隐私验证
   |
   v
OpenSpec 校验
   |
   v
代码审查
   |
   v
合并与归档
```

## 6. 分支管理

采用 Trunk-Based Development。

### 6.1 主分支

`main` 为主分支。

要求：

- 禁止未经审查的直接推送；
- 通过 Pull Request 合并；
- 必须通过项目 CI 门禁；
- 保持可构建状态。

### 6.2 功能分支

命名：

```text
feat/<change-id>-<slug>
```

### 6.3 修复分支

命名：

```text
fix/<change-id>-<slug>
```

### 6.4 维护分支

命名：

```text
chore/<slug>
```

### 6.5 重构分支

命名：

```text
refactor/<slug>
```

### 6.6 紧急修复分支

命名：

```text
hotfix/<slug>
```

分支应保持短生命周期，完成后及时合并。

## 7. 提交规范

建议使用 Conventional Commits。

示例：

```text
feat: add session isolation
fix: prevent dns policy bypass
refactor: separate routing module
test: add tunnel failure tests
docs: update network standards
chore: update dependencies
```

提交应保持单一目的，避免将无关功能、格式化和重构混在同一提交中。

默认使用 Squash Merge。

## 8. Rust 代码质量

遵循 `docs/standards/rust.md`。

重点要求：

- 明确模块职责；
- 使用结构化错误；
- 避免无意义 panic；
- 避免无界并发；
- 避免不必要的 unsafe；
- 避免敏感数据泄漏；
- 为安全关键逻辑提供测试。

## 9. 依赖管理

新增依赖前评估：

- 是否有必要；
- 是否已有现成依赖可满足；
- 维护活跃度；
- 安全漏洞；
- 许可证；
- Rust 版本要求；
- 平台支持；
- 传递依赖；
- 性能和内存成本。

不得为了方便引入未经审查的依赖。

依赖升级应检查 changelog、破坏性变化和安全公告。

## 10. 测试要求

测试标准以 `docs/testing/testing.md` 为准。

至少覆盖：

- 单元测试；
- 组件测试；
- 集成测试；
- 网络故障测试；
- DNS 泄漏测试；
- IPv4/IPv6 泄漏测试；
- 会话隔离测试；
- 敏感日志扫描。

安全关键变更不得仅依靠编译通过作为验收依据。

## 11. CI 门禁

根据仓库实际结构配置以下检查（仓库存在 Rust workspace 后生效；未建立前标记为“待建设”）：

```bash
cargo fmt --all -- --check

cargo clippy --workspace --all-targets --all-features -- -D warnings

cargo test --workspace

cargo build --workspace

cargo audit
```

此外还应执行 OpenSpec strict validation（按当前安装版本支持的命令，针对 `docs/openspec/`）。

若某项工具尚未安装或配置，应明确标记为未配置，不得报告为通过。

## 12. Pull Request 要求

PR 描述应包含：

- 变更目的；
- 关联 Change ID；
- 修改内容；
- 影响模块；
- 安全影响；
- 隐私影响；
- 配置兼容性；
- 测试结果；
- 已知限制。

涉及路由、DNS、隧道、身份、会话、日志和系统权限的变更必须重点审查。

## 13. 版本管理

采用语义化版本：

```text
MAJOR.MINOR.PATCH
```

- MAJOR：不兼容的 API、配置或系统行为变更。
- MINOR：向后兼容的新功能。
- PATCH：向后兼容的问题修复。

实际版本发布流程以项目发布规范为准。

## 14. 完成交付标准

任务完成必须满足：

- 代码已实现；
- OpenSpec 已同步；
- 测试已补充；
- 相关检查已执行；
- 文档已更新；
- 已知风险已说明；
- 未完成事项已明确列出。

交付报告必须列出实际执行的命令和结果。

不得声称未执行的测试已经通过。

## 15. 相关文档

- `AGENTS.md`
- `docs/openspec.md`
- `docs/architecture.md`
- `docs/standards/rust.md`
- `docs/standards/network.md`
- `docs/security/security.md`
- `docs/testing/testing.md`
- `docs/deployment/deployment.md`