# MVP 验收说明（M1 用户态代理）

> 状态：代码骨架与核心模块已实现部分能力；完整端到端验收需在隔离环境执行。

## 已自动化验证（本地）

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

覆盖：配置校验、状态机 Fail Closed、策略默认拒绝/显式允许、subject/session、SOCKS5 入站认证/拒绝、上游失败阻断、DNS 转发/超时不回退/缓存隔离、日志脱敏。

## 待隔离网络环境验证（手工/脚本）

- IPv4/IPv6/DNS 旁路：在容器/VM 中仅放行受控上游，确认无直连。
- 系统 DNS 未接管声明：M1 不修改系统 DNS，需在文档中提示用户显式配置代理/DNS。
- 并发隔离：多 subject 并发压测，确认缓存/连接上下文无串用。

## 观测面 O1
- 配置 `[observability] enabled=true` 后可在回环访问 `/healthz` `/readyz` `/status`。
- `ready=false` 当状态为 init/degraded/blocked/shutdown/policy_ready。
- 响应仅白名单字段，无敏感信息。

## IPv6 / AAAA（V1）
- 域名解析：A 优先，无可用 A 再 AAAA；两者都走受控 DNS/缓存/Fail Closed。
- SOCKS5 目标 IPv6 地址受同一策略/上游路径约束。
- 未实现 Happy Eyeballs；IPv6 上游不可达时阻断。

## 已知限制

- M1 不接管系统路由/防火墙/DNS。
- 入站超时/并发限额配置已定义，但运行路径强制执行需补齐。
- DNS 仅 UDP 转发路径实现与测试；TCP 监听/DoT/DoH 未实现。
- 连接池为最小隔离账本，未做真实 TCP 连接复用。

## 本次 gap-closure 补充（自动化）

- `cargo fmt --all -- --check`：通过（修复后）
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`：通过
- `cargo test --workspace`：52 passed
- `cargo audit`：未执行（环境未安装 `cargo-audit`）

## 仍待环境验证

- 隔离网络命名空间/VM 中验证：DNS 仅走配置上游；上游不可用时无直连；IPv6 旁路检查。
- 长连接空闲超时行为（当前实现为 relay 总超时包装，需按真实空闲语义复核）。

## 沙箱泄漏测试（netns）

前置：Linux + `unshare -rn` + `ip` + `python3`；先构建二进制。

```bash
cargo build --workspace
bash tests/sandbox/leak_test.sh
# 或
python3 tests/sandbox/leak_test.py
```

语义：
- `PASS`：断言通过。
- `SKIP`（exit 77）：环境不支持 user/net namespace。
- `FAIL`（exit 1）：发现泄漏风险或断言失败。

覆盖：受控上游成功转发；DNS 失败阻断且目标计数不增；上游失败阻断且目标计数不增；netns 内外部地址不可达对照。
未覆盖：veth 多命名空间完整拓扑、IPv6 真实旁路、真实外网。

## R1（mvp-m1-hardening）

- 域名 CONNECT：先受控 DNS 解析，成功后使用解析出的 IP 连接上游（上游不再二次解析域名）；DNS 无答案/超时/无可用地址时阻断，不建立上游连接。
- 启动日志包含边界告警：仅保护显式代理流量，未接管系统路由/防火墙/DNS。
- DNS 监听服务不复用代理 subject 缓存。


## M2 takeover 2A（隔离环境验收）

- 前置：Linux，具备 `ip`/`nft`/`unshare -rn`；`TRUSTLENS_TAKEOVER_EXEC=authorized` 仅用于隔离 netns/VM。
- 控制面：`tests/sandbox/takeover_apply_rollback_netns_test.sh` 验证未授权拒绝、授权 apply/rollback、故障注入回滚。
- 数据面范围：TCP + DNS(53)；UDP(非53)/其他 L4 默认阻断（Fail Closed），记录原因码；不承诺匿名。
- 未验证：真实宿主机 apply/rollback、真实 SSH 端到端豁免、全量 UDP/QUIC。
