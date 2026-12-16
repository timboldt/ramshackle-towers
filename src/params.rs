//! User-facing knobs. Add new ones here; the server, the CLI and the page all read this struct.

use serde::{Deserialize, Serialize};

/// Which generator builds the scene.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The stacking grammar (`grammar.rs`): whimsical towers on a rock.
    #[default]
    Tower,
    /// A town on a terraced crag, crowned by a castle (`crag/`).
    Crag,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Params {
    pub mode: Mode,
    pub seed: u64,
    /// Target number of modules (houses and towers).
    pub count: usize,
    /// 0 = children sit within their host's footprint; higher = they hang further out ("plausible to Seuss").
    pub overhang: f64,
    /// Probability weight of proposing a tower instead of a house.
    pub towers: f64,
    /// Random yaw and tilt.
    pub wobble: f64,
    /// Longest stilt allowed, in world units.
    pub stilt: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params { mode: Mode::Tower, seed: 4217, count: 16, overhang: 0.6, towers: 0.2, wobble: 0.5, stilt: 3.2 }
    }
}

impl Params {
    /// Set a field from `key=value` text (used by the CLI).
    pub fn set(&mut self, kv: &str) -> Result<(), String> {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("expected key=value, got {kv:?}"))?;
        let num = || v.parse::<f64>().map_err(|e| format!("{k}: {e}"));
        match k {
            "mode" => {
                self.mode = match v {
                    "tower" => Mode::Tower,
                    "crag" => Mode::Crag,
                    _ => return Err(format!("mode: expected tower or crag, got {v:?}")),
                }
            }
            "seed" => self.seed = v.parse().map_err(|e| format!("seed: {e}"))?,
            "count" => self.count = v.parse().map_err(|e| format!("count: {e}"))?,
            "overhang" => self.overhang = num()?,
            "towers" => self.towers = num()?,
            "wobble" => self.wobble = num()?,
            "stilt" => self.stilt = num()?,
            _ => return Err(format!("unknown parameter {k:?}")),
        }
        Ok(())
    }
}
