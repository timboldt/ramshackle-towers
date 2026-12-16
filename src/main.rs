use std::time::Instant;

use clap::{Parser, Subcommand};
use towers::{grammar, params::Params};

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
    /// Headless grammar check: modules placed and rejection counts per seed
    Stats {
        #[arg(long, default_value_t = 1)]
        first: u64,
        #[arg(long, default_value_t = 10)]
        n: u64,
        /// Parameter overrides, e.g. overhang=1.2 towers=0.4
        overrides: Vec<String>,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().cmd {
        Cmd::Serve { port } => towers::server::serve(port).await?,
        Cmd::Stats { first, n, overrides } => stats(first, n, &overrides)?,
    }
    Ok(())
}

fn stats(first: u64, n: u64, overrides: &[String]) -> Result<(), String> {
    let mut par = Params::default();
    for kv in overrides {
        par.set(kv)?;
    }
    println!("seed      mods  tries  collide  noSupport  tooLong  skipped    ms");
    let (mut placed, mut tries) = (0, 0);
    for seed in first..first + n {
        let t0 = Instant::now();
        let t = grammar::build(&Params { seed, ..par.clone() });
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        let s = &t.stats;
        placed += t.modules.len();
        tries += s.tries;
        println!("{seed:<9} {:>4} {:>6} {:>8} {:>10} {:>8} {:>8} {ms:>5.1}", t.modules.len(), s.tries, s.collide, s.no_support, s.too_long, s.skipped);
    }
    println!("mean modules placed: {:.1} / {}   mean tries: {:.0}", placed as f64 / n as f64, par.count, tries as f64 / n as f64);
    Ok(())
}
