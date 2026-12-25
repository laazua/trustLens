use super::exec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunOutcome {
    pub ok: bool,
    pub message: String,
}

pub fn create_tun(name: &str) -> TunOutcome {
    let r = exec::run("ip", &["tuntap", "add", "dev", name, "mode", "tun"]);
    if r.ok {
        TunOutcome {
            ok: true,
            message: "tun created".into(),
        }
    } else {
        TunOutcome {
            ok: false,
            message: r.stderr,
        }
    }
}

pub fn up_tun(name: &str, cidr: &str) -> TunOutcome {
    let a = exec::run("ip", &["addr", "add", cidr, "dev", name]);
    if !a.ok {
        return TunOutcome {
            ok: false,
            message: a.stderr,
        };
    }
    let u = exec::run("ip", &["link", "set", "dev", name, "up"]);
    if u.ok {
        TunOutcome {
            ok: true,
            message: "tun up".into(),
        }
    } else {
        TunOutcome {
            ok: false,
            message: u.stderr,
        }
    }
}

pub fn add_fwmark_route(table: u32, mark: u32, tun: &str) -> TunOutcome {
    let r1 = exec::run(
        "ip",
        &[
            "route",
            "add",
            "default",
            "dev",
            tun,
            "table",
            &table.to_string(),
        ],
    );
    if !r1.ok {
        return TunOutcome {
            ok: false,
            message: r1.stderr,
        };
    }
    let r2 = exec::run(
        "ip",
        &[
            "rule",
            "add",
            "fwmark",
            &mark.to_string(),
            "table",
            &table.to_string(),
        ],
    );
    if r2.ok {
        TunOutcome {
            ok: true,
            message: "route added".into(),
        }
    } else {
        TunOutcome {
            ok: false,
            message: r2.stderr,
        }
    }
}

pub fn rollback_tun(name: &str, table: u32, mark: u32) -> TunOutcome {
    let _ = exec::run(
        "ip",
        &[
            "rule",
            "del",
            "fwmark",
            &mark.to_string(),
            "table",
            &table.to_string(),
        ],
    );
    let _ = exec::run("ip", &["route", "flush", "table", &table.to_string()]);
    let r = exec::run("ip", &["link", "del", "dev", name]);
    if r.ok || r.stderr.contains("Cannot find") {
        TunOutcome {
            ok: true,
            message: "tun rolled back".into(),
        }
    } else {
        TunOutcome {
            ok: false,
            message: r.stderr,
        }
    }
}
