mod app;
#[allow(dead_code)]
mod config;
#[allow(dead_code)]
mod core;
#[allow(dead_code)]
mod dns;
#[allow(dead_code)]
mod identity;
#[allow(dead_code)]
mod observability;
#[allow(dead_code)]
mod policy;
mod proxy;
#[allow(dead_code)]
mod session;
#[allow(dead_code)]
mod takeover;
mod transport;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("helper") {
        use std::io::Read;
        let mut input = String::new();
        if std::io::stdin().read_to_string(&mut input).is_err() {
            eprintln!("failed to read stdin");
            std::process::exit(2);
        }
        println!("{}", takeover::run_helper_stdio(&input));
        return;
    }
    if args.get(1).map(String::as_str) == Some("takeover-render") {
        let cfg = takeover::TakeoverApplyConfig {
            uids: vec![1000],
            cgroups: vec![],
            fwmarks: vec![],
            exempt_ports: vec![22],
            dns_redirect_port: 1053,
            block_dot: true,
            ..Default::default()
        };
        print!("{}", takeover::nft::render_nft_rules(&cfg, 1053, 1));
        return;
    }
    let code = app::run(args).await;
    std::process::exit(code);
}
