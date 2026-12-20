//! One entry point for every generator: `build` dispatches on `Params::mode` and returns what the
//! template, server and CLI need, so none of them depend on a particular generator.

use serde::Serialize;

use crate::crag;
use crate::grammar;
use crate::mesh::Scene;
use crate::params::{Mode, Params};

/// Per-generator counters, for the `stats` CLI and the page's status line.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
pub enum Stats {
    Tower {
        modules: usize,
        #[serde(flatten)]
        grammar: grammar::Stats,
    },
    Crag(crag::Stats),
}

impl Stats {
    /// One short line for the page's status bar.
    pub fn summary(&self) -> String {
        match self {
            Stats::Tower { modules, grammar } => format!("{modules} modules · {} tries", grammar.tries),
            Stats::Crag(s) => format!("{} tiers · {:.0} m high · {:.0} m radius · {} flights · {} houses", s.tiers, s.height, s.radius, s.flights, s.town.houses),
        }
    }
}

pub struct Model {
    pub scene: Scene,
    /// Yaw whose axes the vanishing-point guides follow.
    pub guide_yaw: f64,
    pub stats: Stats,
}

/// Build the scene for `par`. Deterministic for a given `par`.
pub fn build(par: &Params) -> Model {
    match par.mode {
        Mode::Tower => {
            let t = grammar::build(par);
            let guide_yaw = t.root_yaw();
            Model { stats: Stats::Tower { modules: t.modules.len(), grammar: t.stats }, scene: t.scene, guide_yaw }
        }
        Mode::Crag => {
            let c = crag::build(par);
            Model { scene: c.scene, guide_yaw: c.guide_yaw, stats: Stats::Crag(c.stats) }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;

    use super::*;
    use crate::camera::Camera;

    #[test]
    fn dispatches_on_mode_and_templates_each() {
        for mode in [Mode::Tower, Mode::Crag] {
            let m = build(&Params { mode, ..Default::default() });
            assert_eq!(matches!(m.stats, Stats::Crag(_)), mode == Mode::Crag);
            let (c, r) = m.scene.sphere();
            let cam = Camera::framing(c, r, DVec3::new(0.62, 0.34, 1.0), 30.0, 300, 350);
            let t = crate::template::template(&m.scene, m.guide_yaw, &cam, -40.0);
            assert!(!t.visible.is_empty() && !t.guides.is_empty(), "{mode:?}: empty template");
        }
    }
}
