use std::{io::Write, net::SocketAddr, path::PathBuf};

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(version, about = "Serve folders over HTTP with a calm web UI")]
struct Cli {
    /// Folder to serve read-only to everyone (ignored when --config is given).
    #[arg(default_value = ".", env = "RCP_PATH")]
    path: PathBuf,
    /// Config file with users, groups and volumes (see docs/config.md).
    #[arg(short, long, env = "RCP_CONFIG")]
    config: Option<PathBuf>,
    /// Port to listen on [default: 3923, or the config's server.port].
    #[arg(short, long, env = "RCP_PORT")]
    port: Option<u16>,
    /// Address to bind [default: 0.0.0.0, or the config's server.bind].
    #[arg(short, long)]
    bind: Option<std::net::IpAddr>,
    /// Read a password from stdin, print its hash for the config's [users], and exit.
    #[arg(long)]
    hash_password: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let cli = Cli::parse();

    if cli.hash_password {
        eprint!("Password: ");
        std::io::stderr().flush().ok();
        let mut pw = String::new();
        std::io::stdin().read_line(&mut pw)?;
        let pw = pw.trim_end_matches(['\r', '\n']);
        anyhow::ensure!(!pw.is_empty(), "empty password");
        println!("{}", rs_copyparty::auth::hash_password(pw));
        return Ok(());
    }

    let mut settings = match &cli.config {
        Some(c) => rs_copyparty::config::load(c)?,
        None => rs_copyparty::config::quick(&cli.path)?,
    };
    let port = cli.port.or(settings.port).unwrap_or(3923);
    let bind = cli.bind.or(settings.bind).unwrap_or([0, 0, 0, 0].into());
    for v in settings.vfs.volumes() {
        let shown = v.root.display().to_string();
        let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown).to_string();
        tracing::info!("volume /{} → {shown}", v.url);
    }

    let addr = SocketAddr::new(bind, port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("cannot listen on {addr} (is the port in use?)"))?;
    tracing::info!("open http://localhost:{port}");
    if let Some(d) = std::env::var_os("RCP_STATE") {
        settings.state = Some(d.into());
    }
    let app = rs_copyparty::app_with(settings).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
