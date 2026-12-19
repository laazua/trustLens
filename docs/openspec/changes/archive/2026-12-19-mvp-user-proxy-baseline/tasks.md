# Tasks

## 1. 工程骨架与配置基线

- [x] 1.1 建立 Rust workspace 与最小二进制骨架（`Cargo.toml`、`rust-toolchain.toml`、`src/main.rs`、`src/app/mod.rs`），并验证 `cargo fmt --all -- --check`、`cargo build --workspace` 在空骨架可执行。
- [x] 1.2 定义配置模型与加载校验（`src/config/`，TOML：监听地址、认证凭据、上游出口、DNS 上游、超时/限额）；验证非法配置（缺上游/非回环未显式允许/空凭据）被拒绝的单元测试通过。
- [x] 1.3 建立日志白名单初始化（`src/observability/`，tracing 字段约束/脱敏辅助）；验证日志测试或快照确认不输出密码/token/cookie/正文/完整 URL。

## 2. 核心类型、策略与 Fail Closed

- [x] 2.1 定义核心类型（`src/core/`：`SubjectId`、`SessionId`、目标地址、策略决策、错误类型、状态机枚举）；验证类型/状态转换单元测试通过。
- [x] 2.2 实现策略引擎（`src/policy/`）：默认拒绝、显式允许匹配、不可判定/冲突拒绝、仅允许配置上游出口；验证允许/拒绝/冲突/缺失上游的单元测试通过（含负向）。
- [x] 2.3 实现 Fail Closed 状态守卫：`init/degraded/blocked/shutdown` 下受保护请求不得转发；验证状态机单元测试覆盖上游不可用、策略不可判定、启动配置失败场景。

## 3. Subject/Session 与 SOCKS5 入站

- [x] 3.1 实现 subject 凭据校验与 session 创建（`src/identity/`、`src/session/`）；验证有效凭据通过、无效/缺失凭据拒绝、session 含不透明 ID 且绑定 subject 的单元测试通过。
- [x] 3.2 实现 SOCKS5 TCP CONNECT 入站（`src/proxy/`）：握手、认证子协商、CONNECT 解析、错误响应、超时/并发限制；验证合法 CONNECT、UDP ASSOCIATE 拒绝、畸形输入拒绝的集成测试通过。
- [x] 3.3 将入站请求接入策略与会话上下文；验证未授权不建上游、已授权才进入策略判定的集成测试通过。

## 4. 受控上游转发与连接隔离

- [x] 4.1 实现上游出口适配器接口与单一上游实现（`src/transport/`）；验证上游连接失败/超时时返回阻断错误且无直连回退的测试通过（含故障注入）。
- [x] 4.2 实现按隔离键分区的连接上下文/池（同 subject+目标+上游+安全属性才可复用）；验证不同 subject 不复用、相同 subject 可控复用（若启用）的并发测试通过。
- [x] 4.3 端到端验证 SOCKS5 CONNECT 经受控上游转发成功路径；验证目标可达时转发字节正确、上游不可达时连接被阻断的集成测试通过。

## 5. 受控 DNS 转发与隔离

- [x] 5.1 实现本地 DNS 转发器（`src/dns/`）：本地 UDP/TCP 监听、向配置上游转发、超时与错误处理；验证正常解析、上游超时/失败不回退的集成测试通过。
- [x] 5.2 实现 DNS 缓存按隔离键分区与 TTL/容量限制；验证跨 subject 不复用缓存、TTL 过期行为的单元/集成测试通过。
- [x] 5.3 接入“DNS 失败阻断依赖解析的连接”路径；验证域名目标在 DNS 失败时不建立上游连接的集成测试通过。

## 6. 安全验证与文档交付

- [x] 6.1 增加敏感日志/错误回显检查（自动化测试或脚本）；验证凭据/正文/完整 URL/完整 DNS 历史不出现在日志输出。
- [x] 6.2 增加隔离网络环境下的 MVP 验收说明与测试脚本（IPv4/IPv6/DNS 旁路检查按 M1 用户态边界编写）；验证文档命令可执行或明确标注待环境。
- [x] 6.3 更新 `README.md`/示例配置（虚构值）与相关 docs 的实现状态说明；验证示例配置通过校验、文档与 spec 无冲突。

## Workflow follow-up

- Archive the change after implementation and verification are complete: run `openspec archive "mvp-user-proxy-baseline"` from `docs/openspec/` and sync approved deltas into `docs/openspec/specs/`.
- Verify archived result with `openspec status --change "mvp-user-proxy-baseline"` / `openspec list --json` as supported by the installed CLI.
