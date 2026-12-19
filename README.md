# trustLens

trustLens 是一个基于 Rust 的网络隐私保护网关项目。

目标：通过流量隔离、身份解耦、加密传输、出口管理和数据最小化，降低用户真实身份、网络位置、账号信息与网络活动之间的关联风险。

> 状态：M1 用户态 MVP **实现中**（非完整可用产品）。已落地配置校验、策略/状态机、subject/session、SOCKS5 入站、受控上游转发、DNS 受控转发与缓存隔离基线；系统级 TUN/路由/DNS 接管未实现。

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
- OpenSpec：[`docs/openspec/`](docs/openspec/)（当前 change：`mvp-user-proxy-baseline`）
- MVP 验收说明：[`docs/testing/mvp-acceptance.md`](docs/testing/mvp-acceptance.md)

## 关键边界

- 不承诺绝对匿名/不可追踪。
- 受保护流量 Fail Closed：上游/策略/DNS 不可用时阻断，不静默直连。
- M1 仅保护显式配置代理的流量；不接管系统 DNS/路由/防火墙。
