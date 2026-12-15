# Notes for AI coding assistants

- Plain ES modules plus three.js 0.160 (pinned) and Vite. No framework, no TypeScript.
- `src/grammar.js` must stay runnable in Node (no DOM or WebGL). `npm run stats` exercises it. Run it after any grammar change and compare mean modules placed and tries.
- Geometry is world-space triangle soup (`[[Vector3,Vector3,Vector3], ...]`). Shared Vector3 instances across triangles are common: **clone before mutating** (an earlier bug transformed shared roof vertices multiple times).
- Triangles must face outward (`orient()`): silhouette detection depends on face normals.
- Determinism: everything random comes from the seeded `mulberry` RNG passed down from `build()`. Never call `Math.random()` in the grammar.
- Template visibility tolerance (`eps` in `template.js`) is in world units, tuned for scenes ~10–20 units across.
- Code style is dense, so keep diffs focused. Prefer adding parameters to `P` in `main.js` and passing them through `build(par)`.
