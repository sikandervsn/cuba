# Cuba vs professional CAD, and what it needs to compete

Honest snapshot of Cuba **1.0** against the tools engineers use today. Other tools' figures are their vendors' published requirements (December 2026); Cuba's are measured on an i7-12700H laptop. ✅ = has it, ◐ = basic version, ✗ = missing.

## At a glance

| | **Cuba 1.0** | SolidWorks | Fusion 360 | Onshape | FreeCAD | CATIA / NX / Creo |
|---|---|---|---|---|---|---|
| Download | **26 MB** (50 MB installed) | many GB | 8.5 GB | browser | 428 MB | many GB |
| Minimum RAM (published) | **~230 MB used** with the robot arm open | 16 GB | 8 GB | browser | not published | workstation class |
| Graphics | **any OpenGL 3.3 GPU, integrated is fine** | certified cards | DirectX 11, 1 GB | WebGL | OpenGL | certified cards |
| Starts in (typical) | **< 1 s** | 20–60 s | 15–40 s | 10 s + login | 5–10 s | 30 s+ |
| Account / internet needed | **no** | licence | yes | yes | no | licence server |
| Price | **free, source available** | paid | subscription | subscription | free | enterprise |
| Driven by AI agents (MCP / JSON) | **✅ native** | ✗ | ◐ (API) | ◐ (API) | ◐ (Python) | ◐ (API) |
| Every GUI action is a replayable command | **✅** | ✗ | ✗ | ◐ | ◐ | ✗ |
| Parametric history + sketch constraints | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Extrude / revolve / sweep / loft / coil | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Fillet / chamfer / shell / draft / holes with threads | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Direct edits (push/pull, delete face, split) | ✅ | ✅ | ✅ | ◐ | ◐ | ✅ |
| Sheet metal | ◐ flat length | ✅ | ✅ | ✅ | ◐ | ✅ |
| Assemblies + mates | ◐ planar, concentric | ✅ | ✅ | ✅ | ◐ | ✅ |
| Interference / section / measure | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| 2D drawings | ◐ auto 4-view SVG | ✅ | ✅ | ✅ | ✅ | ✅ |
| Simulation | → separate product, Cuba Sim (upcoming) | ✅ | ✅ | ◐ | ◐ | ✅ |
| STEP / IGES / STL / 3MF | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Surfacing | ✗ | ✅ | ✅ | ✅ | ◐ | ✅ |
| CAM | ✗ | add-on | ✅ | partner | ◐ | ✅ |
| Real-time collaboration / PDM | ✗ | PDM | ✅ | ✅ | ✗ | PLM |
| Windows / macOS / Linux / browser | Win ✅ · Mac, Linux: build from source (untested) · web ✗ | Win | Win, Mac | web | all | Win |

**Where Cuba already wins:** size and speed, no account, works fully offline, free, and the only one built for AI agents first. An agent modelled a 4-part drone (237 operations) in about 20 s and a 6-part F450 frame in 2.5 s, and a person can open the result and keep editing every step.

**Where it is behind:** breadth. The giants have 25+ years of features, a richer sketcher, assemblies, drawings and CAE.

## Features to add, in priority order

### P0 — modelling parity (makes Cuba a daily driver)
1. **Sketcher UX**: on-canvas dimensions, drag-to-solve, fully-defined colouring, construction geometry, sketch on any face, project/convert edges, offset entities, sketch fillets and text.
2. **Reference geometry**: planes (offset, angle, 3-point, mid-plane), axes, points, coordinate systems.
3. **Persistent topological naming**, so editing an early feature never breaks fillets and holes downstream.
4. **Parameters and equations**: global variables, expressions in any field, configurations / design tables.
5. **Multi-body parts**: bodies list, combine, keep tool body, move/copy body.
6. **Robust fillets**: variable radius, face fillets, setback, and clear error highlighting when a fillet fails.
7. **Rollback bar** (autosave, crash recovery and feature reordering are already in 1.0).

### P1 — assemblies and drawings (makes it usable for products)
8. **Full mate set**: distance, angle, tangent, gear, rack, slot, cam, limit mates; sub-assemblies; component patterns.
9. **Exploded views, motion study, bill of materials.**
10. **Standard parts library**: fasteners, bearings, motors, profiles (Toolbox / McMaster-style).
11. **Drawings**: section, detail, auxiliary views; GD&T and tolerances; BOM tables and balloons; templates; PDF and DXF/DWG export.
12. **Sheet metal**: base/edge flanges, hems, reliefs, unfold and flat-pattern DXF.

### P2 — advanced geometry
13. **Surfacing**: boundary, fill, loft and sweep surfaces, knit, thicken, curvature and zebra analysis, G2 splines.
14. **Mesh to B-rep**: reverse engineering of scans and STLs into editable features.
15. **Weldments / frames**, **mold tools** (draft analysis, parting lines, cavity).

### P3 — engineering and manufacturing
16. **Real FEA**: tetrahedral meshing, contacts, bolts, nonlinear materials, buckling, fatigue; CFD later.
17. **CAM**: 2.5D and 3-axis toolpaths with G-code post-processors.
18. **3D printing hand-off**: send to Bambu Studio / PrusaSlicer / Cura in one click; printability checks (overhangs, thin walls).
19. **Generative / topology optimisation.**

### P4 — data and teams
20. **Version control for designs**: history, branches and merge (git-like), visual diff between versions.
21. **Cloud sync and share links**, comments and markup, real-time co-editing.

### P5 — platform
22. **macOS and Linux installers**, **browser (WebAssembly) version**.
23. **Plugin SDK and scripting console** (Python and JavaScript), macro recording from the timeline.
24. **Photoreal rendering** (PBR materials, ray tracing), appearances and decals.
25. **Auto-update, code signing**, opt-in crash reports, localisation, accessibility.
26. **More formats**: Parasolid (x_t), ACIS (sat), JT, DXF/DWG import, OBJ / glTF / USD export.

### P6 — AI-native: how Cuba becomes *better* than the giants
27. **Text-to-CAD and image-to-CAD** built in: describe or sketch a part; get an editable feature tree, not a dead mesh.
28. **Vision for agents**: an MCP command that returns a rendered picture of the model from any view, so an agent can check its own work.
29. **Design intent and natural-language edits**: "make the wall 2 mm thicker", "add M3 holes on a 30.5 mm square".
30. **AI design review**: manufacturability, cost, weight and strength suggestions with one-click fixes.
31. **Auto-dimensioned drawings and BOMs** generated from the model.
32. **Agent-safe sandbox**: a permission list per MCP session (which folders it can write), a dry-run mode, and diffs of what an agent changed.
