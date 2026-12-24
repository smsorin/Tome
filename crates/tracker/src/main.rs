use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context;
use clap::Parser;
use tracing_subscriber::EnvFilter;
use tracker::AppState;

/// Web UI for a directory of LogSeq-style Markdown notes.
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// Root of the notes graph (contains pages/ and journals/). Must be a jj repo root.
    #[arg(default_value = ".")]
    dir: PathBuf,

    /// Port to listen on.
    #[arg(short, long, default_value_t = 4747)]
    port: u16,

    /// Listen on all interfaces instead of localhost only.
    #[arg(long, conflicts_with = "bind")]
    listen_all: bool,

    /// Address to bind to (default: 127.0.0.1).
    #[arg(long)]
    bind: Option<IpAddr>,
}

impl Args {
    fn addr(&self) -> SocketAddr {
        let ip = match (self.bind, self.listen_all) {
            (Some(ip), _) => ip,
            (None, true) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            (None, false) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        };
        SocketAddr::new(ip, self.port)
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let repo = vcs::Repo::open(&args.dir)?;
    let graph = graph::Graph::open(repo.root())?;
    tracing::info!(root = %repo.root().display(), "opened graph");

    let app = tracker::router(Arc::new(AppState { graph, repo }));
    let addr = args.addr();
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("listening on http://{addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("install SIGTERM handler");
    tokio::select! {
        _ = ctrl_c => {},
        _ = term.recv() => {},
    }
    tracing::info!("shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_addr_is_localhost() {
        let args = Args::parse_from(["tracker"]);
        assert_eq!(args.addr(), "127.0.0.1:4747".parse().unwrap());
    }

    #[test]
    fn listen_all_binds_unspecified() {
        let args = Args::parse_from(["tracker", "--listen-all", "-p", "9000"]);
        assert_eq!(args.addr(), "[::]:9000".parse().unwrap());
    }

    #[test]
    fn bind_and_listen_all_conflict() {
        assert!(Args::try_parse_from(["tracker", "--listen-all", "--bind", "0.0.0.0"]).is_err());
    }
}
