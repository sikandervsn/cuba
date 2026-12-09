# Cuba Pro vs SolidCraft 0.59: head to head (9 Dec 2026)

Same laptop and the same parts in both apps, each built from a script (`tests/h2h/`).
SolidCraft 0.59.0 is the official Windows x64 portable download, checked against its published SHA-256.
Cuba Pro is the release build of branch `pro`.
Both use the same geometry engine (Cuba pins a 6 Dec snapshot of it; SolidCraft 0.59 is from 8 Dec).

## Size and start-up

| | Cuba Pro | SolidCraft 0.59 | Cuba |
|---|---|---|---|
| Download | 51.9 MB exe | 174 MB zip / 132 MB installer | **3.4× smaller** |
| On disk | **51.9 MB**, one file | **495 MB** (517 MB main exe) | **9.5× smaller** |
| Memory with the window open | **77–98 MB** | **364–500 MB** (2–4 processes) | **about 5× less** |
| Window open, first launch | 1.05 s | 1.06 s | same |
| Window open, second launch | **0.25 s** | 0.57 s | **2.3× faster** |

## Modelling speed (best of 3 runs, whole command-line run including start-up)

| Part | Cuba | SolidCraft | Winner | Same result? |
|---|---|---|---|---|
| Plate with 400 holes | **8.5 s** | 28.8 s | **Cuba, 3.4× faster** | yes, 143 451.332 mm³ in both |
| Box + boss, 6 fillets | 0.24 s | 0.25 s | tie | yes, 52 548.594 mm³ |
| Spring, 10 turns | 1.29 s | **0.75 s** | SolidCraft 1.7× | yes, 1 973.921 mm³ |
| Product enclosure (fillet, shell, 4 screw bosses with gussets, 60-hole vent grid) | 4.2 s | **3.4 s** | SolidCraft 1.2× | 0.5% apart (each app shapes its gussets its own way) |
| Loft rectangle → circle, shelled | 5.1 s | **1.9 s** | SolidCraft 2.8× | yes, 14 481.992 mm³ |
| Modelled M10 thread | 3.7 s | **1.8 s** | SolidCraft 2.1× | yes, 2 088.229 mm³ in both |

Where the time goes (profiled in both):

- **Shell:** the engine's shell itself takes 4.7 s in Cuba and 2.0 s in SolidCraft.
- **Exact volume (mass properties):** 1.04 s in Cuba for the spring and 0.23 s in SolidCraft.
- **Thread:** the helical sweep and cut are about 2× slower in Cuba.

All three are engine code, not Cuba's, so the cause is the older engine snapshot Cuba pins.

## Where Cuba lags (the gap map)

### A. Speed: fix by updating the engine (biggest win, one change)
1. Shell 2.4× slower, mass properties 4.5× slower, threads 2× slower: update Cuba's pinned engine to SolidCraft 0.59's.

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
- Cuba's run now prints per-step build times and the four parts of its after-build step (`CUBA_PROFILE=1`), like SolidCraft's `--timings`.

## Where Cuba wins (for the post)
- **10× smaller** on disk (52 MB vs 495 MB) and **5× less memory** (under 100 MB vs 364–500 MB).
- **3.4× faster** on a plate with 400 holes (8.5 s vs 28.8 s), with identical geometry.
- **Opens in 0.25 s** (SolidCraft 0.57 s).
- Same answers: on 5 of 6 test parts the volume matches SolidCraft's to the thousandth of a mm³.
