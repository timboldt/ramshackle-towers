# Design notes

Notes from the conversation that started this project.

## Premise

Fantasy illustration such as stacked whimsical towers doesn't ignore physics. It follows a relaxed version of it:
- Every overhang has a visible support, just an undersized one: stilts, brackets, corbels.
- Modules stack with lateral offsets, often wider than what is under them.
- Materials go from heavy to light with height: rock, then stone, then plank, then tower.
- Small tilts everywhere; nothing is quite square.

These are easy for a generator. The hard part, line quality and restraint, stays with the human, so the output is a construction template rather than finished art.

## Why 3D, then project

Drawing works best when you think in 3D. Building the model in 3D gives you:
- Correct perspective, including ellipse degree changing with height relative to the horizon.
- Hidden lines to "draw through" (Drawabox style).
- Cross-contours that make surfaces read as volume.
- Consistent cast shadows.
- A camera you can choose for composition.

Artists cheat projection on purpose. Keep the model honest and expose the cheats as knobs: perspective strength (lens angle), wobble, and later exaggeration.

## Scaffolding levels (fade as skill grows)

1. **Thumbnails.** A sheet of silhouettes to pick a composition from. Implemented.
2. **Massing.** Boxes, cylinders and roof wedges, with supports. Implemented as the visible and hidden edge layers.
3. **Construction.** Floor lines, window grid, contours. Implemented.
4. **Light plan.** Light direction and shadow zones. Implemented; no light arrow yet.

Print in non-photo blue, pencil and ink over it, scan, then drop the blue channel.

## Generalizing to other styles

Split the system into three layers:
1. **Growth process**: code.
2. **Style vocabulary**: data, such as the module kit, proportions, materials by height, support rule and ornament.
3. **Line vocabulary**: data, such as stroke weight and hatch density. This matters only if the code ever does the inking.

Different styles need different processes, not just different kits:

| Style | Growth process | Support rule |
|---|---|---|
| Ramshackle stack (current) | Additive stacking with overhang | Undersized stilts and braces |
| Elven tower | Branching (L-system / space colonization) | Arches, curved buttresses |
| Castle | Enclosure: hull, then towers at vertices, then keep | Real masonry |
| Dwarven hold | Subtractive carving of a rock mass | The rock |
| Cliff town | Path-driven accretion plus wall epochs | Terrain plus plinths |

Hybrids come from composing processes, where one process's output becomes the next one's substrate.

## The silhouette problem

Bottom-up grammars get detail right and overall shape mediocre. Two fixes:
- **Envelope-guided growth.** Give a target silhouette (parametric, or sketched) and only accept placements that move the structure toward filling it, like space colonization (Runions et al. 2007) does for trees.
- **Composition rules.** One dominant vertical, a few secondary peaks, and an asymmetry budget, checked and used to reject.

## Roadmap ideas

- [ ] Target-silhouette envelope (parametric shapes first, then a drawn outline).
- [ ] Style files: move the kit and constants out of `grammar.rs` into data (start from `Params` and the consts at the top of `grammar.rs`).
- [ ] Light-direction arrow and a cast-shadow-only layer, separate from form shadow.
- [ ] Ellipse guides: draw the minor axis on cylinder rings.
- [ ] Page setup: paper size, margins, printed scale bar, seed and parameter footer.
- [ ] Collision for stilts and balconies.
- [ ] Space-colonization grower for elven spires.
- [ ] Cliff-town mode: terraced heightfield, path reinforcement by agents, wall epochs.
- [x] Port to Rust. Done as a single binary serving a thin three.js page; the depth and shadow passes run on a CPU rasterizer, so there is no GPU readback.

## Related ideas from the same conversation

- **Highway interchanges.** Instead of solving a turning-movement matrix, simulate history: agents log delay per movement, a planner adds a ramp when delay crosses a threshold, and the ramp is routed through whatever 3D space is left. That gives Shanghai-style spaghetti in which every ramp exists for a reason. Animate cars as `(edge, s, v)` with IDM car-following and gap acceptance at merges.
- **Cliff towns.** Grow them rather than lay them out: terrain, then a keep on a defensible high point, then desire paths reinforced by walkers, then plots accreting along busy paths, then walls built by epoch once density passes a threshold.
