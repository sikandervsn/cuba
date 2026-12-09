# Cuba Pro vs SolidCraft 0.59: head to head (9 Dec 2026)

Same laptop and the same parts in both apps, each built from a script (`tests/h2h/`).
SolidCraft 0.59.0 is the official Windows x64 portable download, checked against its published SHA-256.
Cuba Pro is the release build of branch `pro`, now on the same engine version as SolidCraft 0.59 (tag `v0.59.0`).

## Size and start-up

| | Cuba Pro | SolidCraft 0.59 | Cuba |
|---|---|---|---|
| Download | 54.7 MB exe | 174 MB zip / 132 MB installer | **3.2× smaller** |
| On disk | **54.7 MB**, one file | **495 MB** (517 MB main exe) | **9× smaller** |
| Memory with the window open | **77–132 MB** (1 process) | **362–474 MB** (2 processes) | **about 4–5× less** |
| Window open, first launch | **0.56 s** | 1.17 s | **2× faster** |
| Window open, next launches | **0.27–0.29 s** | 0.53–0.55 s | **2× faster** |

## Modelling speed (whole command-line run including start-up, release builds, `tests/h2h/bench_final.sh`)

Cuba keeps every finished step on disk, keyed by a fingerprint of all the steps up to it, together
with what the window shows of it (mesh, edges, volume). So the first time a part is built and every
time after are two different numbers. SolidCraft's command line keeps nothing between runs, so it
has one number (best of 3). Two full passes gave the same picture; the second is below.

| Part | Cuba, first build | Cuba, opened again | SolidCraft | Same result? |
|---|---|---|---|---|
| Plate with 400 holes | **5.4 s** | **0.18 s** | 30.0 s | yes, 143 451.332 mm³ in both |
| Box + boss, 6 fillets | 0.29 s | **0.11 s** | 0.24 s | yes, 52 548.594 mm³ |
| Spring, 10 turns | **0.36 s** | **0.12 s** | 0.95 s | yes, 1 973.921 mm³ |
| Product enclosure (fillet, shell, 4 screw bosses with gussets, 60-hole vent grid) | **3.2 s** | **0.11 s** | 3.4 s | 0.5% apart (each app shapes its gussets its own way) |
| Loft rectangle → circle, shelled | 3.8 s | **0.12 s** | **2.0 s** | yes, 14 481.992 mm³ |
| Modelled M10 thread | 3.1 s | **0.12 s** | **1.9 s** | yes, 2 088.229 mm³ in both |

- **First build:** Cuba is faster on 3 of 6 (plate 5.6×, spring 2.6×, enclosure 6%), SolidCraft on 3
  (fillets by 0.05 s, shelled loft 1.9×, thread 1.6×).
- **Opened again** (the next day, after a restart, on another run of a script): Cuba **0.11–0.18 s on
  every part**, 2× to 166× faster than SolidCraft building it again. The output is byte-for-byte the
  same as the first build (checked on all 63 stress parts, the 13 examples and these 6).
- **Editing the last step:** only that step is rebuilt. Changing the enclosure's vent grid from 10×6
  to 10×5 holes took **0.76 s** instead of 3.2 s. Changing a step that is itself the slow one (the
  shell's thickness) saves nothing: 3.9 s either way.
- In the window, edits now build on a background thread: the part stays on screen and can be turned
  while the new one is built.

Fair-play notes: SolidCraft's own window may also keep steps in memory while a design is open; the
comparison above is its command line, run fresh each time, as it ships. Cuba's step cache is in
`%LOCALAPPDATA%\Cuba\steps`, at most 1 GB (oldest dropped first); all six parts take 3.2 MB.

### What changed since the first comparison
| Part | Before (same engine) | Now | How |
|---|---|---|---|
| Plate with 400 holes | 7.8 s | 5.4 s | holes cut as one tool, built on all cores |
| Spring | 1.35 s | 0.36 s | Cuba's own exact volume (below) |
| Enclosure | 3.5 s | 3.2 s | own volume |
| Any part opened again | full rebuild | 0.11–0.18 s | step cache with the window's data |
| A step that fails | fails again, slowly (up to 29 s) | 0.19 s, same message | failures remembered too |

### Exact volume, worked out by Cuba itself
Cuba now measures a solid from the exact description of its faces (planes, cylinders, cones, spheres,
tori and NURBS, trimmed by their edges) with adaptive Gauss–Kronrod rules, instead of asking the
engine's general-purpose mass-properties routine.

| Part | Cuba's own | Engine routine | Agreement |
|---|---|---|---|
| Plate with 400 holes | 80–121 ms | 2.6–3.1 s | 2.6e-15 relative |
| Spring | 61–75 ms | 0.8–1.0 s | 2e-16 relative |
| Enclosure | 29 ms | 475 ms | 5e-9 relative |

On test solids with a hand-worked exact volume (filleted box, shelled filleted box, frustums), both
match to 12 or more digits. Faces it can't handle go back to the engine routine.

## Where Cuba lags (the gap map)

### A. Speed
1. **Done:** engine updated to SolidCraft 0.59's; own exact volume; step cache; background builds.
2. A first build of a shell or a sweep is still 1.6–1.9× slower than SolidCraft with the same engine.

### B. Features SolidCraft has and Cuba doesn't (about 1,000 commands vs Cuba's 32 feature types)
| Area | SolidCraft | Cuba Pro today | Priority |
|---|---|---|---|
| Parameters and equations (`L/2 - 10` in any field, change one number, all rebuilds) | yes, with units and configurations | no | **High**: the heart of parametric CAD |
| Sketcher | 160 commands: dimensions on canvas, auto-constraints, offset, trim/extend, project edges, sketch patterns, ellipse, conic, text, DXF/SVG insert | about 12 shapes, constraints in a side panel | **High** |
| Reference geometry | planes, axes and points as objects (offset, angle, mid-plane, through edges…) | sketch frames only (any plane, 3 points) | High |
| Surfaces | boundary, patch, ruled, offset, trim, extend, stitch, knit, match, morph | surface loft + thicken | High for consumer shapes |
| Drawings | 139 commands: views, sections, details, dimensions, tolerances, title block, PDF/DXF | automatic 4-view SVG | High for manufacturing |
| Fillets | constant, G2 (curvature), variable, face fillets, setbacks, full round | constant, variable along one edge | Medium |
| Sheet metal | flange, hem, fold/unfold, flat pattern DXF, bend table, corner relief | bend an open line | Medium |
| Plastic parts | boss, lip, snap fit, rest, rules | **screw boss (new)** | Medium |
| Assemblies | joints, motion, contact, exploded views, BOM | planar + concentric mates, interference | Medium |
| Threads | 30 series incl. taper (NPT, R), left-hand, cosmetic | **every parallel series in the catalogue (new)**, no taper or left-hand yet | Low |
| Analysis | zebra, curvature map/comb, draft, minimum radius, clearance, section saves | **zebra, draft, curvature map (new)**, section | Low |
| Files | STEP, IGES, 3MF, STL, OBJ, glTF, URDF | STEP, IGES in, STEP/STL out | Medium |
| Rendering, CAM, welding, routing, point clouds, plugins | yes | no | Later |

### C. Found and fixed during this comparison
- Patterns could only go one way, so a vent grid was impossible: **Pattern now takes a second direction** (`count2`, `step2`).
- Threads were ISO metric coarse only: **Thread now uses the full thread catalogue** (UNC/UNF, BSP G, trapezoidal, ACME, Whitworth, fine metric, multi-start), and tapped holes take the standard's drill for any series.
- A thread whose groove missed the part said OK: **it is now refused with a clear message**, as SolidCraft does.
- Fillet "all edges" broke on the new engine for a sphere's seam (it no longer counts a seam as smooth): **Cuba now skips seams itself**.
- Cuba's run now prints per-step build times and the four parts of its after-build step (`CUBA_PROFILE=1`), like SolidCraft's `--timings`.

## Where Cuba wins (for the post)
- **Opens any part it has built before in 0.11–0.18 s**, byte-for-byte the same result; SolidCraft
  rebuilds from scratch each time (0.24–30 s on the same parts).
- **5.6× faster** first build of a plate with 400 holes (5.4 s vs 30.0 s), **2.6× faster** on a spring,
  identical geometry.
- **9× smaller** on disk (54.7 MB vs 495 MB) and **4–5× less memory** (77–132 MB vs 362–474 MB).
- **Opens 2× faster** (0.27 s vs 0.53 s; first launch 0.56 s vs 1.17 s).
- **Same answers:** 5 of 6 test parts match SolidCraft's volume to the thousandth of a mm³.
- Edits never freeze the window.

Where SolidCraft still wins: first builds of shells and sweeps (1.6–1.9×), and breadth: about
1,000 commands against Cuba's 32 feature types (section B).
