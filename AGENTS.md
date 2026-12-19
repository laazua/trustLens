# trustLens — AI 开发入口

## 1. 项目定位

trustLens 是一个基于 Rust 构建的网络隐私保护网关（Privacy Protection Gateway），致力于通过网络流量隔离、身份解耦、加密传输、出口管理和数据最小化，降低用户真实身份、网络位置、账号信息与网络活动之间的关联风险。

项目采用双层隐私保护架构：

- **A. 基础隐私保护（Baseline Privacy Protection）**：面向普通用户，提供公网 IP 保护、DNS 防泄漏、网络传输加密、会话隔离、访问元数据最小化和网络故障保护。
- **B. 增强隐私保护（Enhanced Privacy Protection）**：面向更高隐私要求的用户和组织，提供多用户身份隔离、独立会话上下文、出口策略管理、元数据生命周期管理和隐私安全审计。

项目核心目标：

1. 降低用户真实公网 IP 和网络位置的暴露风险。
2. 降低内部用户身份与外部网络访问活动之间的关联风险。
3. 减少 Cookie、会话状态和共享资源造成的跨会话关联。
4. 防止 DNS、IPv4、IPv6 和代理故障造成的意外流量泄漏。
5. 最小化网络访问元数据的采集、存储和使用。
6. 建立可检测、可验证、可审计的隐私保护机制。

trustLens 不承诺绝对匿名或不可追踪。浏览器指纹、用户主动登录的账号、终端恶意软件、支付信息、运营商、云平台及上游出口服务商仍可能暴露或关联用户信息。

项目采用规范驱动开发（Specification-Driven Development，SDD），使用 OpenSpec 管理产品需求、系统能力、安全约束和系统行为。

## 2. 唯一入口

本文件是 trustLens 项目唯一的项目级 AI 开发入口。AI Agent 开始任何项目任务前，必须先读取本文件。

禁止新增承担同等职责的项目级指令文件，包括嵌套 `AGENTS.md`、`CLAUDE.md` 或其他重复入口。

专业规范统一存放于 `docs/`，由本文件索引。

AI 不得仅凭本文件摘要实施任务；必须根据任务读取对应专业文档和生效中的 OpenSpec 规范。

所有 AI Agent 必须遵循以下原则：

- 先理解项目规范，再实施代码修改。
- 先定义需求和验收标准，再开始编码。
- 业务行为、安全边界和系统能力必须有明确规格。
- 不得根据个人推测创造产品行为。
- 不得将计划中的能力描述为已经实现的能力。
- 不得为了完成任务而擅自降低安全标准。

### 2.1 语言要求（强制）

- AI 的**思考过程**与**对外输出**必须使用**中文**。
- 代码标识符、命令、协议字段、文件路径等必要技术内容可保留原文；解释与说明必须使用中文。
- 若用户使用其他语言提问，仍以中文完成思考与回复（除非用户明确要求否则）。

## 3. OpenSpec 目录约定

本项目将 OpenSpec 文件统一存放在 `docs/openspec/`。

目录约定：

- OpenSpec 配置：`docs/openspec/config.yaml`
- 规范目录：`docs/openspec/specs/`
- 变更目录：`docs/openspec/changes/`
- 归档目录：`docs/openspec/changes/archive/`

禁止在项目根目录额外创建第二套 OpenSpec 目录。

禁止将 OpenSpec 配置、规格或变更文件复制到其他目录，形成多个事实来源。

执行 OpenSpec CLI 命令时，优先从 `docs/openspec/` 目录运行，并根据实际安装版本确认 CLI 支持的工作目录参数。

OpenSpec 管理原则：

1. 已批准的主规范是当前系统行为的事实来源。
2. 未批准的 Change 不代表已经生效的系统能力。
3. 正在实施的 Change 必须明确标记实施状态。
4. 完成并验证的 Change 才能归档。
5. 归档时必须确保主规范已经正确更新。
6. 不得未经项目负责人确认修改已经生效的安全和隐私规范。

## 4. 规范索引

项目专业规范统一放在 `docs/` 中。

| 文档 | 职责 |
|---|---|
| `docs/openspec.md` | OpenSpec 工作流、Change 管理和校验要求 |
| `docs/architecture.md` | 系统架构、模块边界、数据流和技术选型 |
| `docs/development.md` | 开发流程、工程环境、协作和交付要求 |
| `docs/standards/rust.md` | Rust 编码规范、错误处理、异步和模块设计 |
| `docs/standards/network.md` | 网络协议、代理、隧道、路由和连接管理规范 |
| `docs/standards/api.md` | 管理 API、接口契约和版本管理规范 |
| `docs/standards/configuration.md` | 配置管理、默认值、校验和密钥管理 |
| `docs/security/security.md` | 网络安全、身份隔离、访问控制和安全边界 |
| `docs/security/privacy.md` | 隐私保护、元数据最小化和数据生命周期 |
| `docs/testing/testing.md` | 单元测试、集成测试、网络泄漏测试和质量门禁 |
| `docs/deployment/deployment.md` | Linux、Docker、网络权限和部署要求 |
| `docs/openspec/specs/` | 当前生效的产品与系统行为规范 |
| `docs/openspec/changes/` | 提议中或实施中的变更 |
| `docs/openspec/changes/archive/` | 已完成并归档的变更 |

以上专业文档按阶段建立。

如果文档尚不存在、内容为空或无法读取，AI 必须明确指出，不得假设其中已有规则，也不得将本文件中的索引描述当作专业规范已经建立。

## 5. 技术栈基线

### 核心开发

- 编程语言：Rust
- Rust 工具链：Rust Stable
- 异步运行时：Tokio
- 序列化：Serde
- 配置管理：TOML
- 错误处理：thiserror、anyhow（根据错误边界合理选择）
- 日志与可观测性：tracing

### 网络与协议

- HTTP 服务：Hyper
- 管理 API：Axum
- TLS：rustls
- HTTP 代理：HTTP CONNECT
- SOCKS 代理：SOCKS5
- 网络隧道：WireGuard
- DNS：Hickory DNS 或经过评估的维护中方案
- 网络接口：Linux TUN
- 防火墙：nftables
- 网络控制：netlink

### 测试与质量

- 单元测试：Rust `#[test]`
- 异步测试：Tokio Test
- 集成测试：Rust Integration Tests
- 依赖安全：cargo audit
- 静态检查：cargo clippy
- 格式检查：cargo fmt
- 构建检查：cargo build

### 部署

- 优先支持：Linux
- 容器部署：Docker
- 服务管理：systemd
- 网络控制：Linux TUN / nftables
- 后续评估：OpenWrt、软路由及多节点部署

未经项目负责人确认，不得擅自替换 Rust、Tokio 等核心技术栈，或引入会显著改变系统架构的基础设施。

具体依赖版本以 `Cargo.toml`、`Cargo.lock` 和 `rust-toolchain.toml` 为准。

所有新增依赖必须评估：

1. 项目维护状态。
2. 安全漏洞和依赖风险。
3. 开源许可证。
4. 性能和资源消耗。
5. 平台兼容性。
6. 是否存在更简单、更安全的实现方式。

## 6. 任务执行流程

每项任务必须按以下步骤执行。

### 1. 理解任务

确认任务目标、涉及模块、业务范围、技术边界和验收条件。

### 2. 读取规范

必须读取：

- 根目录 `AGENTS.md`
- `docs/openspec.md`
- 任务涉及的专业规范
- 相关 OpenSpec 主规范
- 相关的进行中 Change

### 3. 判断变更类型

以下情况必须先创建或更新 OpenSpec Change：

- 新增或修改产品能力。
- 修改网络代理或隧道行为。
- 修改身份隔离和会话管理行为。
- 修改 DNS、路由或出口策略。
- 修改隐私数据采集和保留策略。
- 修改安全边界或权限模型。
- 修改对外 API 契约。
- 修改部署行为或系统级网络控制。

以下情况可以直接处理：

- 拼写和格式修正。
- 不改变系统行为的纯文档维护。
- 不影响架构、安全和外部行为的简单代码重构。

纯技术重构若涉及安全边界、网络数据流或模块职责，必须先进行设计评估。

### 4. 方案确认

存在以下情况时，必须先说明并取得项目负责人确认：

- 产品需求不明确。
- 存在多个重要架构选择。
- 涉及破坏性变更。
- 涉及身份隔离或数据留存策略变化。
- 涉及系统防火墙、路由和网络权限。
- 涉及密钥、认证或安全机制。
- 与现有 OpenSpec 规范存在冲突。

不得自行决定重要的安全策略和产品行为。

### 5. 实施

按照已确认的 OpenSpec Change 和任务清单实施。

遵循以下原则：

- 小步提交。
- 模块职责清晰。
- 优先使用成熟、经过评估的依赖。
- 安全敏感功能必须先写测试。
- 重要功能必须考虑失败场景。
- 不允许通过硬编码绕过安全策略。
- 不允许为了方便而保存不必要的用户信息。

### 6. 验证

根据任务执行适用的：

- cargo fmt
- cargo clippy
- cargo test
- cargo build
- cargo audit
- 网络协议集成测试
- DNS 泄漏测试
- IPv4 / IPv6 泄漏测试
- 隧道故障测试
- 会话隔离测试
- 日志敏感信息检查

必须如实报告执行结果。

### 7. 同步规范

确保代码、测试、配置、文档和 OpenSpec 状态一致。

如果实现改变了系统行为，必须同步更新对应规格。

不得出现代码已经实现、OpenSpec 却仍描述旧行为的情况。

### 8. 交付

报告：

1. 实现内容。
2. 对应 OpenSpec Change。
3. 修改文件。
4. 测试和检查命令。
5. 实际执行结果。
6. 未完成事项。
7. 已知风险和技术限制。

## 7. 分支、提交与 CI 门禁

采用 Trunk-Based Development + 短生命周期分支。

### 分支管理

- `main` 是唯一长期分支。
- `main` 保持可构建、可集成状态。
- 禁止直接向 `main` 推送代码。
- 所有变更通过 PR 合并。
- 功能分支尽量保持短生命周期，建议不超过 2～3 天。
- 开发期间定期同步主分支。

分支命名：

- `feat/<change-id>-<slug>`：新功能，对应 OpenSpec Change。
- `fix/<slug>`：问题修复。
- `chore/<slug>`：工程维护。
- `refactor/<slug>`：代码重构。
- `hotfix/<slug>`：紧急修复。

### 提交规范

提交必须原子化，描述真实变更。

不得提交：

- 密钥和访问令牌。
- 生产环境凭据。
- 用户敏感数据。
- 无关构建产物。
- 本地临时配置。
- 未经确认的自动生成文件。

合并采用 Squash Merge，保持主分支线性历史。

### CI 门禁

合入 `main` 前必须通过以下检查：

**Rust Backend**

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace`
- `cargo build --workspace`
- `cargo audit`（CI 环境配置完成后）

**OpenSpec**

- OpenSpec 规格格式检查。
- Change 结构检查。
- `openspec validate --all --strict`。

OpenSpec CLI 命令必须针对 `docs/openspec/` 中的项目配置执行，不得误用根目录第二套配置。

具体 CI 工作流以 `.github/workflows/` 中的实际配置为准。

发布采用语义化版本：

- `vX.Y.Z`

发布前必须完成安全检查、测试和文档同步。

## 8. 不可违反的核心约束

### 8.1 隐私保护原则

1. 默认采用数据最小化原则。
2. 不得无必要采集和存储用户访问历史。
3. 不得记录用户密码、令牌和认证凭据。
4. 默认不得记录完整访问 URL、请求正文和 Cookie。
5. 不得将内部用户 ID、邮箱或用户名透传给目标网站。
6. 不同用户和会话的状态必须严格隔离。
7. 必须明确 DNS、IPv4、IPv6 和隧道的路由策略。
8. 对要求使用隧道的流量，隧道故障时必须 Fail Closed。
9. 隐私保护机制必须能够通过自动化测试验证。
10. 必须明确上游 DNS、云平台、运营商和出口服务商的信任边界。

### 8.2 身份与会话隔离

1. 内部用户身份与外部网络访问身份必须分离。
2. 不得向目标网站传递内部身份标识。
3. 会话凭据应遵循最小权限和生命周期管理原则。
4. 连接池、缓存、DNS 状态和策略上下文必须遵循会话隔离边界。
5. 不得将 IP 地址变化等同于身份匿名。
6. 不得未经设计确认引入复杂的身份映射或会话共享机制。

### 8.3 网络安全

1. 所有网络转发必须经过明确的路由和出口策略。
2. 不得静默绕过代理或隧道直接访问互联网。
3. DNS 流量必须遵循受控解析策略。
4. IPv4 和 IPv6 必须具有一致且明确的保护策略。
5. TLS 证书校验不得被随意关闭。
6. 默认不得进行 TLS 中间人解密。
7. 系统级网络规则必须遵循最小权限原则。
8. 不得未经确认自动修改宿主机防火墙和路由。
9. 管理接口不得默认暴露到不可信网络。
10. 代理服务不得成为开放代理或未授权流量转发节点。

### 8.4 数据与密钥安全

1. 不得硬编码密钥、密码和令牌。
2. 密钥必须通过受控配置或密钥管理机制提供。
3. 不得将敏感信息输出到日志。
4. 不得通过关闭全部审计功能来实现所谓的隐私保护。
5. 安全事件记录应仅包含必要字段。
6. 必须明确数据保留周期和访问控制。
7. 不得在测试快照和示例配置中使用真实生产凭据。

### 8.5 产品能力边界

1. 不得声称 trustLens 实现绝对匿名。
2. 不得声称任何情况下都无法追踪用户。
3. 不得将代理出口 IP 隐藏描述为彻底身份隐藏。
4. 不得将浏览器指纹、Cookie 和用户主动登录身份问题归结为网络代理可以完全解决的问题。
5. 不得忽略运营商和上游服务商的观察能力。
6. 不得提供隐蔽持久化、日志篡改或规避合法调查的功能。
7. 必须如实说明已经实现、正在开发和规划中的能力。

## 9. 按任务加载文档

| 任务类型 | 必须读取 |
|---|---|
| 新产品功能 | 本文件、`docs/openspec.md`、相关 OpenSpec 规范、`docs/development.md` |
| Rust 后端 | 本文件、`docs/architecture.md`、`docs/standards/rust.md` |
| 网络代理 | 本文件、`docs/architecture.md`、`docs/standards/network.md`、相关安全规范 |
| DNS 和网络路由 | 本文件、`docs/standards/network.md`、`docs/security/security.md` |
| 身份隔离 | 本文件、`docs/security/security.md`、`docs/security/privacy.md`、相关 OpenSpec 规范 |
| 会话管理 | 本文件、`docs/architecture.md`、`docs/security/security.md` |
| 隐私数据管理 | 本文件、`docs/security/privacy.md`、相关 OpenSpec 规范 |
| API 设计或修改 | 本文件、`docs/standards/api.md`、相关 OpenSpec 规范 |
| 配置设计或修改 | 本文件、`docs/standards/configuration.md`、相关安全规范 |
| 测试 | 本文件、`docs/testing/testing.md`、被测模块对应规范 |
| 架构调整 | 本文件、`docs/architecture.md`、`docs/development.md`；行为变化时追加 OpenSpec 流程 |
| 部署与配置 | 本文件、`docs/deployment/deployment.md`、相关安全规范 |
| OpenSpec 变更 | 本文件、`docs/openspec.md`、相关主规范和 Change |

如果专业文档不存在或未建立，必须先报告，不得自行假设其内容。

## 10. 完成标准

每项任务完成前，必须确认：

- 实现满足已确认需求和验收条件。
- 实现行为符合生效中的 OpenSpec 规范。
- 安全和隐私边界得到验证。
- 适用测试、静态检查和构建已经执行。
- 网络泄漏相关功能具有对应负向测试。
- 敏感信息没有进入日志和仓库。
- 配置和文档与实际实现保持一致。
- OpenSpec Change 状态准确。
- 未完成事项和风险得到明确记录。

交付报告至少包含：

1. 实现内容。
2. 对应 OpenSpec Change。
3. 修改文件。
4. 测试和检查命令。
5. 实际执行结果。
6. 未完成事项。
7. 已知风险和技术限制。
8. 安全与隐私影响说明；如无影响，明确写明“无”。