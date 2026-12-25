use super::TakeoverApplyConfig;

/// 生成 nftables 规则（纯文本），不执行。
pub fn render_nft_rules(cfg: &TakeoverApplyConfig, dns_port: u16, proxy_mark: u32) -> String {
    let mut out = String::new();
    out.push_str("add table inet trustlens\n");
    out.push_str("delete table inet trustlens\n");
    out.push_str("add table inet trustlens\n");
    out.push_str("add chain inet trustlens output { type route hook output priority mangle; policy accept; }\n");
    out.push_str("add chain inet trustlens prerouting { type nat hook prerouting priority dstnat; policy accept; }\n");
    out.push_str("add chain inet trustlens output_nat { type nat hook output priority -100; policy accept; }\n");

    // exemptions
    out.push_str("add rule inet trustlens output oifname \"lo\" return\n");
    for port in &cfg.exempt_ports {
        out.push_str(&format!(
            "add rule inet trustlens output tcp dport {port} return\n"
        ));
        out.push_str(&format!(
            "add rule inet trustlens output udp dport {port} return\n"
        ));
    }

    // selector match (uid) - mark selected traffic
    for uid in &cfg.uids {
        out.push_str(&format!("add rule inet trustlens output meta skuid {uid} meta l4proto tcp meta mark set {proxy_mark}\n"));
        out.push_str(&format!("add rule inet trustlens output meta skuid {uid} meta l4proto udp meta mark set {proxy_mark}\n"));
    }
    for cg in &cfg.cgroups {
        out.push_str(&format!("add rule inet trustlens output socket cgroupv2 level 1 \"{cg}\" meta l4proto tcp meta mark set {proxy_mark}\n"));
    }

    // DNS redirect for marked traffic (D1)
    out.push_str(&format!("add rule inet trustlens output_nat meta mark {proxy_mark} udp dport 53 redirect to :{dns_port}\n"));
    out.push_str(&format!("add rule inet trustlens output_nat meta mark {proxy_mark} tcp dport 53 redirect to :{dns_port}\n"));

    // block DoT / other DNS for marked traffic
    if cfg.block_dot {
        out.push_str(&format!(
            "add rule inet trustlens output meta mark {proxy_mark} tcp dport 853 drop\n"
        ));
        out.push_str(&format!(
            "add rule inet trustlens output meta mark {proxy_mark} udp dport 853 drop\n"
        ));
    }
    // block direct marked tcp/udp that is not going to local proxy path? (simplified: block non-lo marked egress except redirected)
    // For safety in M2 plan we mark and rely on route to TUN; here we emit a conservative drop for marked packets not on lo.
    out.push_str(&format!(
        "add rule inet trustlens output meta mark {proxy_mark} oifname != \"lo\" drop\n"
    ));

    out
}

pub fn render_rollback_rules() -> String {
    "delete table inet trustlens\n".to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub ok: bool,
    pub message: String,
}

/// 在当前网络命名空间应用规则（调用方负责隔离）。不修改宿主机的约束由调用方/测试保证。
pub fn apply_in_current_netns(
    cfg: &TakeoverApplyConfig,
    dns_port: u16,
    proxy_mark: u32,
) -> ApplyOutcome {
    let rules = render_nft_rules(cfg, dns_port, proxy_mark);
    let path = "/tmp/opencode/trustlens-nft.rules";
    if std::fs::write(path, &rules).is_err() {
        return ApplyOutcome {
            ok: false,
            message: "write rules failed".to_string(),
        };
    }
    let check = super::exec::run("nft", &["-c", "-f", path]);
    if !check.ok {
        return ApplyOutcome {
            ok: false,
            message: format!("nft check failed: {}", check.stderr),
        };
    }
    let apply = super::exec::run("nft", &["-f", path]);
    if !apply.ok {
        let _ = super::exec::run("nft", &["delete", "table", "inet", "trustlens"]);
        return ApplyOutcome {
            ok: false,
            message: format!("nft apply failed: {}", apply.stderr),
        };
    }
    ApplyOutcome {
        ok: true,
        message: "applied".to_string(),
    }
}

pub fn rollback_in_current_netns() -> ApplyOutcome {
    let r = super::exec::run("nft", &["delete", "table", "inet", "trustlens"]);
    if r.ok || r.stderr.contains("No such file") || r.stderr.contains("does not exist") {
        ApplyOutcome {
            ok: true,
            message: "rolled back".to_string(),
        }
    } else {
        ApplyOutcome {
            ok: false,
            message: r.stderr,
        }
    }
}

pub fn status_in_current_netns() -> ApplyOutcome {
    let r = super::exec::run("nft", &["list", "table", "inet", "trustlens"]);
    if r.ok {
        ApplyOutcome {
            ok: true,
            message: r.stdout,
        }
    } else {
        ApplyOutcome {
            ok: false,
            message: "not applied".to_string(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cfg() -> TakeoverApplyConfig {
        TakeoverApplyConfig {
            uids: vec![1000],
            cgroups: vec![],
            fwmarks: vec![],
            exempt_ports: vec![22],
            dns_redirect_port: 1053,
            block_dot: true,
            ..Default::default()
        }
    }

    #[test]
    fn render_contains_table_and_selector() {
        let r = render_nft_rules(&cfg(), 1053, 0x1);
        assert!(r.contains("add table inet trustlens"));
        assert!(r.contains("meta skuid 1000"));
        assert!(r.contains("tcp dport 53 redirect to :1053"));
        assert!(r.contains("tcp dport 853 drop"));
        assert!(r.contains("tcp dport 22 return"));
    }

    #[test]
    fn rollback_is_delete() {
        assert_eq!(render_rollback_rules(), "delete table inet trustlens\n");
    }
}
