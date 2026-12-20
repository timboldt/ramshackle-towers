# Notes for AI coding assistants

- One Rust crate (lib + `towers` binary). glam (f64 types: `DVec3`, `DMat4`), axum, clap. **No npm or JS build tooling**: `web/` is plain HTML/JS, with three.js loaded from a CDN import map and used for display only. All geometry and template logic lives in Rust.
- Two generators, chosen by `Params::mode`: `tower` (the stacking grammar, `grammar.rs`, retired: keep it building, no new work) and `crag` (`src/crag/`, see `docs/castle-on-craig-plan.md`). Everything downstream goes through `model::build`, which returns the `Scene`, the guide yaw and per-mode stats; nothing outside `model.rs` should call a generator directly.
- After any generator change, run `cargo run --release -- stats --n 100` and compare mean modules placed and tries (tower), or the crag columns with `mode=crag`. Run `cargo test` and `cargo clippy --all-targets -- -D warnings`.
- Geometry is world-space triangle soup (`Vec<[DVec3; 3]>`), stored by value. Build primitives in local space, then place them with `transform_tris`.
- Triangles must face outward (`mesh::orient`/`quad`): silhouette detection and shadow tests depend on face normals. `prims.rs` tests check this (positive volume, every edge twinned); add new primitives to them.
- Determinism: everything random comes from the one `Rng` each generator's `build` creates from `Params::seed`. Never use another source. Iterate hash maps in sorted order wherever output order matters.
- Template visibility tolerance (`EPS_ABS`, `EPS_REL` in `template.rs`): the absolute part scales with the scene radius above radius 40, so tower scenes (radius 9–31, arbitrary units) are unaffected and crag scenes (metres) get a proportionally larger margin.
- New knobs go into `Params` (`params.rs`, including `Params::set` for the CLI) and the `P`/`SLIDERS` lists in `web/app.js` (the last `SLIDERS` field says which mode shows the slider).
- The sun direction rule exists twice: `Camera::sun_dir` in `camera.rs` and `placeSun` in `web/app.js`. Keep them in step.
- Check visual changes without a browser: `cargo run --release -- debug-png --what template|light|depth --out x.png seed=77` (add `mode=crag` for crags; `--zoom 4 --at 0,98,0` frames the crag's summit).
- Where one solid runs into another, the template draws no line at the junction (it only draws mesh edges): add the crossing as `Cat::Edge` lines with `collide::meet`, as the castle does.
