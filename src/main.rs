use std::{io::Write, net::SocketAddr, path::PathBuf};

use anyhow::Context;
use clap::Parser;
use rs_copyparty::log;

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
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rs-copyparty {} can't start.\nError: {e:?}", log::version());
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> anyhow::Result<()> {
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

    let color = log::color();
    log::init(color);
    let mut settings = match &cli.config {
        Some(c) => rs_copyparty::config::load(c)?,
        None => rs_copyparty::config::quick(&cli.path)?,
    };
    let port = cli.port.or(settings.port).unwrap_or(3923);
    let bind = cli.bind.or(settings.bind).unwrap_or([0, 0, 0, 0].into());
    let addr = SocketAddr::new(bind, port);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("cannot listen on {addr} (is the port in use?)"))?;

    let intro = log::intro(
        &log::Intro {
            settings: &settings,
            config: cli.config.as_deref(),
            at: listener.local_addr().unwrap_or(addr),
        },
        color,
    );
    // Not `println!`: that would stop the server when nobody reads the output.
    let _ = writeln!(std::io::stdout(), "{intro}");
    for w in &settings.warnings {
        tracing::warn!("{w}");
    }

    if let Some(d) = std::env::var_os("RCP_STATE") {
        settings.state = Some(d.into());
    }
    let app = rs_copyparty::app_with(settings).into_make_service_with_connect_info::<SocketAddr>();
    tracing::info!("ready");
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
        stop_signal().await;
        tracing::info!("stopping");
        let _ = tx.send(());
    });
    tokio::select! {
        r = serve => r?,
        // Running downloads get a moment, but a paused video must not hold the server up.
        _ = async { let _ = rx.await; tokio::time::sleep(GRACE).await } => {}
    }
    tracing::info!("stopped");
    Ok(())
}

/// How long open downloads may go on after a stop. Short: Docker kills a container that takes too long (10 s by default,
/// 3 s seen on Docker Desktop), and browsers can resume a download.
const GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Ctrl+C, or the stop signal Docker and systemd send.
async fn stop_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
            return;
        }
    }
    ctrl_c.await;
}
