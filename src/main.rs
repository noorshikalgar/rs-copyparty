use std::{net::SocketAddr, path::PathBuf};

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(version, about = "Serve a folder over HTTP with a calm web UI")]
struct Cli {
    /// Folder to serve.
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Port to listen on.
    #[arg(short, long, default_value_t = 3923)]
    port: u16,
    /// Address to bind.
    #[arg(short, long, default_value = "0.0.0.0")]
    bind: std::net::IpAddr,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let cli = Cli::parse();
    let root = cli
        .path
        .canonicalize()
        .with_context(|| format!("cannot open folder {}", cli.path.display()))?;
    anyhow::ensure!(root.is_dir(), "{} is not a folder", root.display());

    let addr = SocketAddr::new(cli.bind, cli.port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("cannot listen on {addr} (is the port in use?)"))?;

    let shown = root.display().to_string();
    let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);
    tracing::info!("serving {shown} on http://localhost:{}", cli.port);
    axum::serve(listener, rs_copyparty::app(root))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
