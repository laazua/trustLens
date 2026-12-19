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
mod transport;

#[tokio::main]
async fn main() {
    let code = app::run(std::env::args().collect()).await;
    std::process::exit(code);
}
