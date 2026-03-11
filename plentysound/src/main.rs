use plentysound::{
    daemon,
    client,
};

use anyhow::Result;

#[cfg(feature = "jemalloc")]
#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("daemon") => daemon::run_daemon().await,
        Some("stop") => client::send_stop().await,
        _ => client::run_or_start_async().await,
    }
}
