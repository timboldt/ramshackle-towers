use std::time::Instant;

use clap::{Args, Parser, Subcommand};
use glam::DVec3;
use towers::{
    camera::Camera,
    model::{self, Stats},
    params::{Mode, Params},
};

#[derive(Parser)]
#[command(about = "Ramshackle towers: procedural towers and crag towns, exported as drawing templates")]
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
    /// Headless generator check: counts per seed (modules and rejections for towers, tiers for crags)
    Stats {
        #[arg(long, default_value_t = 1)]
        first: u64,
        #[arg(long, default_value_t = 10)]
        n: u64,
        /// Parameter overrides, e.g. mode=crag or overhang=1.2 towers=0.4
        overrides: Vec<String>,
    },
    /// Write the drawing template for a view as an SVG file
    Svg {
        /// Line colour
        #[arg(long, default_value = towers::svg::NON_PHOTO_BLUE)]
        ink: String,
        #[command(flatten)]
        view: ViewArgs,
    },
    /// Write the rasterizer's depth or sunlight buffer as a PNG (debugging aid)
    DebugPng {
        /// depth, light or template
        #[arg(long, default_value = "light")]
        what: String,
        #[command(flatten)]
        view: ViewArgs,
    },
}

/// A view of the scene, framed the way the page frames it on first load.
#[derive(Args)]
struct ViewArgs {
    #[arg(long)]
    out: std::path::PathBuf,
    #[arg(long, default_value_t = 900)]
    w: usize,
    #[arg(long, default_value_t = 1000)]
    h: usize,
    /// Lens angle in degrees: small is nearly flat elevation, large is dramatic perspective
    #[arg(long, default_value_t = 30.0)]
    fov: f64,
    /// Light direction, degrees around the vertical relative to the camera
    #[arg(long, default_value_t = -40.0, allow_hyphen_values = true)]
    az: f64,
    /// Frame a sphere this many times smaller than the scene's (to look at a detail)
    #[arg(long, default_value_t = 1.0)]
    zoom: f64,
    /// Centre of the framing as x,y,z (default: the scene's bounding sphere centre)
    #[arg(long, value_parser = parse_point, allow_hyphen_values = true)]
    at: Option<DVec3>,
    /// Parameter overrides, e.g. seed=77 overhang=1.2
    overrides: Vec<String>,
}

fn parse_point(s: &str) -> Result<DVec3, String> {
    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse::<f64>().map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
    match v[..] {
        [x, y, z] => Ok(DVec3::new(x, y, z)),
        _ => Err(format!("expected x,y,z, got {s:?}")),
    }
}

impl ViewArgs {
    fn params(&self) -> Result<Params, String> {
        let mut par = Params::default();
        for kv in &self.overrides {
            par.set(kv)?;
        }
        Ok(par)
    }

    fn camera(&self, par: &Params) -> Camera {
        let (c, r) = model::build(par).scene.sphere();
        Camera::framing(self.at.unwrap_or(c), r / self.zoom, DVec3::new(0.62, 0.34, 1.0), self.fov, self.w, self.h)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match Cli::parse().cmd {
        Cmd::Serve { port } => towers::server::serve(port).await?,
        Cmd::Stats { first, n, overrides } => stats(first, n, &overrides)?,
        Cmd::Svg { ink, view } => {
            let par = view.params()?;
            std::fs::write(&view.out, towers::server::template_document(&par, &view.camera(&par), view.az, &ink, true))?;
        }
        Cmd::DebugPng { what, view } => {
            let par = view.params()?;
            let png = towers::server::debug_image(&what, &par, &view.camera(&par), view.az).ok_or(format!("unknown image {what:?}"))?;
            std::fs::write(&view.out, png)?;
        }
    }
    Ok(())
}

fn stats(first: u64, n: u64, overrides: &[String]) -> Result<(), String> {
    let mut par = Params::default();
    for kv in overrides {
        par.set(kv)?;
    }
    let mut header = false;
    let (mut placed, mut tries) = (0, 0);
    for seed in first..first + n {
        let t0 = Instant::now();
        let m = model::build(&Params { seed, ..par.clone() });
        let ms = t0.elapsed().as_secs_f64() * 1e3;
        match &m.stats {
            Stats::Tower { modules, grammar: s } => {
                if !header {
                    println!("seed      mods  tries  collide  noSupport  tooLong  skipped  noBase  pillars    ms");
                }
                placed += modules;
                tries += s.tries;
                println!("{seed:<9} {modules:>4} {:>6} {:>8} {:>10} {:>8} {:>8} {:>7} {:>8} {ms:>5.1}", s.tries, s.collide, s.no_support, s.too_long, s.skipped, s.no_base, s.pillars);
            }
            Stats::Crag(s) => {
                if !header {
                    println!("seed     tiers  height  radius  minTownRing  flights  ramps  walks  maxGrade  legs  unrouted  walls  arches  strips  stripLen  towers  curtain  keepH  gateSkew  plots  houses  noFit  far  lanes  laneLen    ms");
                }
                println!(
                    "{seed:<9} {:>5} {:>7.1} {:>7.1} {:>12.1} {:>8} {:>6} {:>6} {:>9.1} {:>5} {:>9} {:>6} {:>7} {:>7} {:>9.0} {:>7} {:>8.0} {:>6.1} {:>9.1} {:>6} {:>7} {:>6} {:>4} {:>6} {:>8.0} {ms:>5.1}",
                    s.tiers, s.height, s.radius, s.min_town_ring, s.flights, s.ramps, s.walks, s.max_grade, s.max_legs, s.unrouted, s.walls, s.arches, s.strips, s.strip_len, s.towers, s.curtain_len, s.keep_h, s.gate_skew, s.town.plots, s.town.houses, s.town.no_fit, s.town.far, s.town.lanes, s.town.lane_len
                );
            }
        }
        header = true;
    }
    if par.mode == Mode::Tower {
        println!("mean modules placed: {:.1} / {}   mean tries: {:.0}", placed as f64 / n as f64, par.count, tries as f64 / n as f64);
    }
    Ok(())
}
