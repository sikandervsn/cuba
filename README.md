# Cuba

**An extremely lightweight professional 3D design tool with built-in simulation — for people and AI agents.**

Cuba = parametric CAD (sketches, constraints, extrude/revolve/loft/sweep, fillet/chamfer/shell, assemblies,
sheet metal, STEP/STL/3MF) from the lite [SolidCraft](https://github.com/tangency-labs/solidcraft) engine
+ Cuba's own simulator (stress, thermal, vibration). One command, one MCP server, no GPU required.

| Part | Size | Status |
|---|---|---|
| **Cuba Studio** (`studio/`: GUI + CLI + MCP, full modelling) | ~45 MB single exe | working |
| `cuba` (simulation + unified MCP + launcher) | ~0.5 MB, ~15 MB RAM | working, validated |

Fusion 360 ≈ 2–3 GB, SolidWorks ≈ 15 GB, FreeCAD ≈ 1 GB. Cuba Studio + simulator: **under 50 MB**, no install, no account, runs on integrated graphics.

## Cuba Studio
```bash
cd studio && cargo build --release   # target/release/cuba-studio(.exe); put cuba(.exe) beside it for Simulate
# while developing: cargo build --profile fast  (full-speed code, rebuilds in seconds)
cuba-studio                          # open the window
cuba-studio run examples/bracket.json  # headless: JSON list of commands
cuba-studio mcp                      # MCP server, one tool "cuba" (claude mcp add cuba-studio -- cuba-studio mcp)
```
- **Layout** like other CAD tools: File menu, ribbon tabs SKETCH · SOLID · MODIFY · INSPECT · ASSEMBLE · SIMULATE with labelled tool buttons, Browser (left), Properties (right), Timeline (bottom). Shortcuts: L line, R rectangle, C circle, P polygon, T trim, D constrain, E extrude, F fillet, Q push/pull, H hole, M measure, Ctrl+S save. File › Open also runs the JSON example scripts. Simulation runs in the background.
- **Sketch** on XY/XZ/YZ at any offset: line (polyline with tangent arcs, key A), rectangle, circle, polygon, slot, spline (smooth curve through clicked points)
  (snap 1 mm; shapes inside shapes become holes). **Trim**: click the piece between crossings to delete it, the rest
  rejoins into one outline. **Offset** any shape (sharp corners kept, arcs stay arcs), **round corner** (sketch fillet), bend any side into an arc.
- **Sketch constraints and dimensions**: horizontal, vertical, parallel, perpendicular, equal, coincident, concentric,
  point-on-line, midpoint, tangent, smooth joint, fix; length, distance (also horizontal/vertical), radius, arc radius, angle. Own
  Levenberg–Marquardt solver: drag points and the sketch keeps its constraints; live degrees-of-freedom count
  (green = fully constrained); conflicting constraints are refused. Reopen any sketch with ✎ Edit sketch.
- **Solid**: extrude (join/cut/intersect, symmetric), revolve, sweep along a 3D path with rounded bends (pipes; twist, end scale),
  loft between sketches, coil (helix sweep for springs/threads), box, cylinder, sphere, torus, hole wizard (click a face; plain, tapped M2–M24 with drill sizes, counterbore, countersink).
- **Sheet metal**: bend an open line into a sheet (thickness, inside bend radius, width) with the flat-pattern length from a K-factor.
- **Primitives and transforms**: box (optionally turned to any angle), cylinder along X/Y/Z or any direction, sphere, torus; Move turns/shifts the whole part so far (build one arm, pattern it, swing it into place).
- **Modify**: fillet, chamfer (click edges), shell (click faces to open), push/pull faces, draft, delete face (defeature), split with a plane, linear/circular pattern, mirror.
- **Assemblies**: many parts in one design, each with its own timeline and material. Mates: planar (face on face, with gap),
  flush, concentric (pin in hole); own solver moves parts minimally and counts free DOF; drag parts with Move; ground (📌),
  hide, copy, insert parts from other .cuba files; interference check; STEP/STL export the whole assembly; total mass.
- **Parametric timeline**: click any step to edit its numbers, suppress, delete; undo/redo (Ctrl+Z/Y). The solid after every step is cached, so editing a late step replays only from there; scripts replay once at the end and batch consecutive cuts into one boolean; the exact volume runs on its own thread while the part is meshed. Big designs open in the background.
- **Files**: `.cuba` (JSON), STEP/IGES import (exact round trip), STEP export (other CAD), STL and 3MF export (3D printing; 3MF keeps each part as its own object). Material + live mass/volume.
- **Simulate tab**: stress / heat / vibration coloured right on the 3D model (orbit it, colour legend), or as a deformed picture, and a safe/marginal/fail verdict.
- **Drawings**: A4 SVG sheet with front/top/right/iso views, hidden lines dashed, overall dimensions, scale and title block.
- **Section view**: cut the model open along X, Y or Z with a slider; cut faces show red inside.
- **Measure**: distance between two clicked points (snaps to corners, shows dx/dy/dz) and face area.
- **Real-world test**: `examples/interceptor_drone.json` rebuilds a 4-part bayonet-locked drone frame (237 commands: ogive nose, battery rails, trussed arm hub with motor pads, skirt) in about 16 s; every part matches the reference STLs within 0.25 % of volume with identical bounding boxes.
- **F450 quad frame**: `examples/f450_frame.json` builds a 450 mm X-quad (bottom plate with battery-strap slots, top plate with a 30.5 mm FC pattern, 4 hollow tapered arms with 16/19 mm motor mounts) as a 6-part assembly in about 3.5 s; 238 g in nylon, no interference.
- **Beginner hints** on every tool; Iso/Top/Front/Right views, fit, orbit/pan/zoom.
- Viewport is CPU-projected with a software depth buffer (hidden edges, picking): needs only basic OpenGL.
- The B-rep kernel is SolidCraft's (pure Rust, MIT/Apache), linked as a library: 85 crates, not the full app's 671.

```bash
cuba mcp                 # one MCP server: every CAD tool + fea_simulate
cuba cad <args>          # run the CAD engine directly
cuba run spec.json       # simulation from the command line
claude mcp add cuba -- /path/to/cuba mcp
```
Cuba finds the CAD engine via `$CUBA_CAD`, beside the `cuba` binary, or on `PATH`.
Without it, `cuba mcp` serves simulation only.

**Continuing this project? Start with [docs/HANDOFF.md](docs/HANDOFF.md).** CAD engine setup: `scripts/setup-cad.sh`.

## Roadmap
1. Lite CAD engine: drop GPU/plugins (done), then HTTP and shader tooling; static musl + ARM builds.
2. Better meshing on curved parts; buckling, convection, multi-material.
3. Studio: browser (WASM) build.

---

## Simulation (`cuba run`, MCP tool `fea_simulate`)
Analyses: **static stress** (displacement, von Mises, safety factor), **steady thermal**, **modal** (natural frequencies).
Output: JSON for the agent + optional PNG picture (software-rendered) + optional per-voxel field (`"field":"f.json"`) for colouring a model.

## Use
```bash
cargo build --release            # target/release/cuba
cuba run '{"model":"bracket.stl","material":"pla","fix":["xmin"],"loads":[{"region":"xmax","force":[0,0,-50]}],"png":"out.png"}'
cuba run spec.json
cuba mcp                     # stdio MCP server, tool: simulate
```
Claude Code: `claude mcp add cuba -- /path/to/cuba mcp` (and `claude mcp add solidcraft -- solidcraft-cli mcp`).

Run `cuba` with no args for the full spec. Units: mm, N, MPa, W, °C, Hz.
Regions: `xmin xmax ymin ymax zmin zmax all box:x0,y0,z0,x1,y1,z1`.
Materials: steel stainless aluminum titanium copper pla petg abs nylon, or custom `{E,nu,yield,density,k}`.

## How it works
STL → voxels (ray parity) → uniform hex8 elements. Every element is the same cube, so one element matrix
(with incompatible modes, condensed once — no shear locking) serves the whole mesh: matrix-free
Jacobi-PCG, tiny memory. Stresses are recovered at element corners. Modal uses inverse iteration
with M-orthogonal deflation and lumped mass. Loads are spread over a region by exposed face area.

## Validation (`tests/validate.sh`)
| Case | Theory | cuba |
|---|---|---|
| Cantilever 100×10×10 steel, 100 N: tip deflection | 0.2016 mm | 0.2006 mm |
| Same: bending stress near root | 59–60 MPa | 60.8 MPa (away from supports) |
| Same: 1st natural frequency | ~810 Hz | 813.5 Hz (×2, square section) |
| Bar, 5 W through 100 mm steel: ΔT | 100 °C | 100.0 °C |
| Cylinder STL r10×50, 1 kN tension: stretch | 7.96e-4 mm | 7.84e-4 mm |

## Limits
Voxel boundaries are stair-stepped: stresses on curved surfaces read ~10–15% high, raise `resolution`
for detail. Fixed supports and sharp corners produce singular peaks (use `*_away_from_supports`).
Linear elastic, single material, no contact, no convection/radiation yet.
