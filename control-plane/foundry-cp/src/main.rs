use clap::{Parser, Subcommand};
use foundry_cp::api::router;
use foundry_cp::config::Config;
use foundry_cp::state::AppState;
use foundry_cp::tui;
use std::net::SocketAddr;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "foundry-cp", about = "droid-foundry v1 control plane")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Run the Axum HTTP/SSE daemon and embedded Web Portal
    Serve {
        #[arg(long, env = "FOUNDRY_BIND", default_value = "127.0.0.1:8787")]
        bind: String,
    },
    /// Open the Ratatui operator console against a running daemon
    Tui {
        #[arg(long, default_value = "http://127.0.0.1:8787")]
        api: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("foundry_cp=info".parse()?))
        .init();
    let cli = Cli::parse();
    match cli.command {
        Commands::Serve { bind } => serve(bind).await,
        Commands::Tui { api } => {
            tui::run(api).await.map_err(|e| anyhow::anyhow!(e.to_string()))
        }
    }
}

async fn serve(bind: String) -> anyhow::Result<()> {
    let mut config = Config::load()?;
    config.bind = bind.clone();
    let state = AppState::new(config);
    let app = router(state);
    let addr: SocketAddr = bind.parse()?;
    if !addr.ip().is_loopback() {
        tracing::warn!("binding to {addr}; default is 127.0.0.1");
    }
    tracing::info!("foundry-cp listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
