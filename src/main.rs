use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(about = "Ramshackle towers: procedural stacked towers and drawing templates")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Serve the viewer page and API (run from the repo root so `web/` is found)
    Serve {
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    match Cli::parse().cmd {
        Cmd::Serve { port } => towers::server::serve(port).await,
    }
}
