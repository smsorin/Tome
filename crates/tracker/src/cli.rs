use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;

use clap::Parser;

/// Web UI for a directory of LogSeq-style Markdown notes.
#[derive(Debug, Parser)]
#[command(name = "tracker", version)]
pub struct Args {
    /// Root of the notes graph (contains pages/ and journals/). Must be a jj repo root.
    #[arg(default_value = ".")]
    pub dir: PathBuf,

    /// Port to listen on (0 picks a free port).
    #[arg(short, long, default_value_t = 4747)]
    pub port: u16,

    /// Listen on all interfaces instead of localhost only.
    #[arg(long, conflicts_with = "bind")]
    pub listen_all: bool,

    /// Address to bind to (default: 127.0.0.1).
    #[arg(long)]
    pub bind: Option<IpAddr>,

    /// Refuse to start unless DIR is on a mounted volume rather than the
    /// root filesystem. The Docker image sets this, so notes can't end up
    /// inside the container.
    #[arg(long)]
    pub require_mount: bool,

    /// Pretend today is this date (YYYY-MM-DD). For tests only.
    #[arg(long, hide = true)]
    pub today: Option<chrono::NaiveDate>,
}

impl Args {
    pub fn addr(&self) -> SocketAddr {
        let ip = match (self.bind, self.listen_all) {
            (Some(ip), _) => ip,
            (None, true) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            (None, false) => IpAddr::V4(Ipv4Addr::LOCALHOST),
        };
        SocketAddr::new(ip, self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_addr_is_localhost() {
        let args = Args::parse_from(["tracker"]);
        assert_eq!(args.addr(), "127.0.0.1:4747".parse().unwrap());
        assert_eq!(args.dir, PathBuf::from("."));
        assert_eq!(args.today, None);
        assert!(!args.require_mount);
    }

    #[test]
    fn require_mount_flag() {
        assert!(Args::parse_from(["tracker", "--require-mount"]).require_mount);
    }

    #[test]
    fn today_override_is_parsed() {
        let args = Args::parse_from(["tracker", "--today", "2026-12-24"]);
        assert_eq!(args.today, chrono::NaiveDate::from_ymd_opt(2026, 12, 24));
        assert!(Args::try_parse_from(["tracker", "--today", "tomorrow"]).is_err());
    }

    #[test]
    fn listen_all_binds_unspecified() {
        let args = Args::parse_from(["tracker", "--listen-all", "-p", "9000"]);
        assert_eq!(args.addr(), "[::]:9000".parse().unwrap());
    }

    #[test]
    fn explicit_bind() {
        let args = Args::parse_from(["tracker", "notes", "--bind", "192.168.1.5"]);
        assert_eq!(args.addr(), "192.168.1.5:4747".parse().unwrap());
        assert_eq!(args.dir, PathBuf::from("notes"));
    }

    #[test]
    fn bind_and_listen_all_conflict() {
        assert!(Args::try_parse_from(["tracker", "--listen-all", "--bind", "0.0.0.0"]).is_err());
    }
}
