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
    /// Crag: number of tiers, counting the apron and the summit.
    pub tiers: usize,
    /// Crag: summit height above the apron, in metres.
    pub crag_height: f64,
    /// Crag: direction the town flank faces, degrees around the vertical from +x toward +z.
    pub town_dir: f64,
    /// Crag: angular width of the town flank, in degrees.
    pub town_width: f64,
    /// Crag: 0 = terraces all round; 1 = a sheer cliff on the far side, the summit leaning over it.
    pub lean: f64,
    /// Crag: summit radius the castle needs, in metres.
    pub castle_size: f64,
    /// Crag: how many plots get a house, 0 to 1 (fewer downhill and toward the cliff flank).
    pub houses: f64,
    /// Crag: 0 = houses square to the keep's axes; 1 = square to their own stretch of path.
    pub axis_jitter: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params { mode: Mode::Tower, seed: 4217, count: 16, overhang: 0.6, towers: 0.2, wobble: 0.5, stilt: 3.2, tiers: 5, crag_height: 90.0, town_dir: 110.0, town_width: 180.0, lean: 0.8, castle_size: 22.0, houses: 0.85, axis_jitter: 0.0 }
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
            "tiers" => self.tiers = v.parse().map_err(|e| format!("tiers: {e}"))?,
            "crag_height" => self.crag_height = num()?,
            "town_dir" => self.town_dir = num()?,
            "town_width" => self.town_width = num()?,
            "lean" => self.lean = num()?,
            "castle_size" => self.castle_size = num()?,
            "houses" => self.houses = num()?,
            "axis_jitter" => self.axis_jitter = num()?,
            _ => return Err(format!("unknown parameter {k:?}")),
        }
        Ok(())
    }
}
