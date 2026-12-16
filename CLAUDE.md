# Notes for AI coding assistants

- One Rust crate (lib + `towers` binary). glam (f64 types: `DVec3`, `DMat4`), axum, clap. **No npm or JS build tooling**: `web/` is plain HTML/JS, with three.js loaded from a CDN import map and used for display only. All geometry and template logic lives in Rust.
- After any grammar change, run `cargo run --release -- stats --n 100` and compare mean modules placed and tries. Run `cargo test` and `cargo clippy --all-targets -- -D warnings`.
- Geometry is world-space triangle soup (`Vec<[DVec3; 3]>`), stored by value. Build primitives in local space, then place them with `transform_tris`.
- Triangles must face outward (`mesh::orient`/`quad`): silhouette detection and shadow tests depend on face normals. `prims.rs` tests check this (positive volume, every edge twinned); add new primitives to them.
- Determinism: everything random comes from the `Rng` created in `grammar::build` from `Params::seed`. Never use another source. Iterate hash maps in sorted order wherever output order matters.
- Template visibility tolerance (`EPS_ABS`, `EPS_REL` in `template.rs`) is in world units, tuned for scenes ~10–20 units across.
- New knobs go into `Params` (`params.rs`, including `Params::set` for the CLI) and the `P`/`SLIDERS` lists in `web/app.js`.
- The sun direction rule exists twice: `Camera::sun_dir` in `camera.rs` and `placeSun` in `web/app.js`. Keep them in step.
- Check visual changes without a browser: `cargo run --release -- debug-png --what template|light|depth --out x.png seed=77`.
