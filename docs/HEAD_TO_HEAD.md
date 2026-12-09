# Cuba Pro vs SolidCraft 0.59: head to head (9 Dec 2026)

Same laptop and the same parts in both apps, each built from a script (`tests/h2h/`).
SolidCraft 0.59.0 is the official Windows x64 portable download, checked against its published SHA-256.
Cuba Pro is the release build of branch `pro`, now on the same engine version as SolidCraft 0.59 (tag `v0.59.0`).

## Size and start-up

| | Cuba Pro | SolidCraft 0.59 | Cuba |
|---|---|---|---|
| Download | 54.5 MB exe | 174 MB zip / 132 MB installer | **3.2× smaller** |
| On disk | **54.5 MB**, one file | **495 MB** (517 MB main exe) | **9× smaller** |
| Memory with the window open | **77–132 MB** (1 process) | **362–474 MB** (2 processes) | **about 4–5× less** |
| Window open, first launch | **0.56 s** | 1.17 s | **2× faster** |
| Window open, next launches | **0.27–0.29 s** | 0.53–0.55 s | **2× faster** |

## Modelling speed (best of 3 runs, repeated twice, whole command-line run including start-up)

| Part | Cuba | SolidCraft | Winner | Same result? |
|---|---|---|---|---|
| Plate with 400 holes | **7.8 s** | 29.1–29.5 s | **Cuba, 3.7× faster** | yes, 143 451.332 mm³ in both |
| Box + boss, 6 fillets | 0.24–0.27 s | **0.19–0.21 s** | SolidCraft (0.05 s) | yes, 52 548.594 mm³ |
| Spring, 10 turns | 1.35 s | **0.90 s** | SolidCraft 1.5× | yes, 1 973.921 mm³ |
| Product enclosure (fillet, shell, 4 screw bosses with gussets, 60-hole vent grid) | 3.5 s | **3.3 s** | about even (SolidCraft 6%) | 0.5% apart (each app shapes its gussets its own way) |
| Loft rectangle → circle, shelled | 3.4 s | **1.8 s** | SolidCraft 1.9× | yes, 14 481.992 mm³ |
| Modelled M10 thread | 2.9 s | **1.8 s** | SolidCraft 1.6× | yes, 2 088.229 mm³ in both |

Moving Cuba to SolidCraft 0.59's engine (this round) made the shelled loft 5.1 → 3.4 s, the thread
3.7 → 2.9 s and the enclosure 4.2 → 3.5 s, with every test part and all 13 examples giving the same
volumes as before.

Where the rest of the time goes (profiled in both):
- **Shell:** the engine's shell call takes 3.1 s in Cuba and 2.0 s in SolidCraft, same engine version; not yet explained.
- **Spring:** exact volume takes about 0.9 s in Cuba; SolidCraft spends similar time on its validation step, so its total work is close, and Cuba's extra time is building display data (mesh, edge lines) that a script run doesn't show.
- **Thread:** the helical sweep and cut.

## Where Cuba lags (the gap map)

### A. Speed
1. **Done:** engine updated to SolidCraft 0.59's (shell, thread, enclosure all faster).
2. Shell still 1.7× slower than SolidCraft with the same engine: find what SolidCraft's evaluation does differently.
3. Script runs (`cuba run`) build display data no one sees: skip the face list (and edge lines unless a drawing is exported).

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
- **9× smaller** on disk (54.5 MB vs 495 MB) and **4–5× less memory** (77–132 MB vs 362–474 MB).
- **3.7× faster** on a plate with 400 holes (7.8 s vs 29.1 s), with identical geometry.
- **Opens 2× faster** (0.27 s vs 0.53 s; first launch 0.56 s vs 1.17 s).
- Same answers: on 5 of 6 test parts the volume matches SolidCraft's to the thousandth of a mm³.
