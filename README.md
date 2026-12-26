# trustLens

trustLens 是一个基于 Rust 的网络隐私保护网关项目。

目标：通过流量隔离、身份解耦、加密传输、出口管理和数据最小化，降低用户真实身份、网络位置、账号信息与网络活动之间的关联风险。

> 状态：M1 用户态 MVP 基线（非完整可用产品）。已落地配置校验、策略/状态机、subject/session、SOCKS5 入站、受控上游转发、受控 DNS 解析与缓存隔离；域名目标按 R1/V1 使用受控 DNS 解析结果建连（A 优先、无 A 回退 AAAA；上游不二次解析域名）；系统级 TUN/路由/DNS 接管未实现。

## 快速检查

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
```

## 配置

参考 [`config.example.toml`](config.example.toml)（示例值，需自行替换）。配置使用 TOML，启动前会校验：默认仅监听回环、必须配置上游与 DNS、凭据不能为空。

## 文档

- 项目入口：[`AGENTS.md`](AGENTS.md)
- 架构：[`docs/architecture.md`](docs/architecture.md)
- OpenSpec：[`docs/openspec/`](docs/openspec/)（主 specs 已同步；进行中 change 见 `docs/openspec/changes/`）
- MVP 验收说明：[`docs/testing/mvp-acceptance.md`](docs/testing/mvp-acceptance.md)

## 运行

```bash
cargo run -- config.example.toml
```

## 观测面 O1（已实现最小基线）
- 可选本地回环只读端点：`/healthz` `/readyz` `/status`（默认关闭，默认 127.0.0.1）。
- 状态/原因码计数白名单输出；不暴露凭据/完整 URL/请求体/DNS 明细。
- 非回环监听需显式 `allow_non_loopback=true`。

## M2 系统接管（2A MVP 骨架+数据面）

- 代码含 `[takeover]` 配置校验与 helper 白名单契约（默认关闭）；实际宿主机 apply/rollback 需显式授权（`TRUSTLENS_TAKEOVER_EXEC=authorized`）且建议仅在隔离 netns/VM 执行，不自动修改宿主机网络。
- 2A 数据面：TUN 捕获选中范围 TCP，按策略/受控 DNS/单一 SOCKS5 上游链路转发；DNS(53) 走 D1 重定向。
- 不支持流量 Fail Closed：UDP(非53)/其他 L4 默认阻断并记录原因码；不承诺 UDP/QUIC 全量支持，不承诺匿名。

## 关键边界

- 不承诺绝对匿名/不可追踪。
- 受保护流量 Fail Closed：上游/策略/DNS 不可用时阻断，不静默直连。
- M1 仅保护显式配置代理的流量；不接管系统 DNS/路由/防火墙。
- IPv6：SOCKS5 支持 IPv6 目标；域名解析 V1（A 优先，AAAA 回退），无可用地址 Fail Closed；不做 Happy Eyeballs。
