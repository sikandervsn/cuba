# Cuba

**Extremely light, superfast parametric CAD, for people and AI agents.**

![Cuba building a six-part robot arm from 79 commands in 1.5 seconds](docs/media/cuba-demo.gif)

Cuba = parametric CAD (sketches, constraints, extrude/revolve/loft/sweep, fillet/chamfer/shell, assemblies,
sheet metal, STEP/STL/3MF) on the lite [SolidCraft](https://github.com/tangency-labs/solidcraft) B-rep engine.
One 28 MB installer, one command, one MCP server. Runs on integrated graphics.

Simulation has moved out of Cuba into its own upcoming product, **Cuba Sim** (3D and 2D real-world physics). The prototype solver lives at the repo root (`src/`, binary `cuba-sim`).

**[Download Cuba 1.2.6 for Windows](https://github.com/sikandervsn/cuba/releases/latest/download/Cuba-Setup-x64.exe)**: a per-user installer (no admin rights) that adds `cuba` to PATH, opens `.cuba` files, adds *Open with Cuba* for STL/3MF/STEP/IGES, creates shortcuts and an uninstaller in Apps & Features (`--silent` for scripted installs).

**Cuba 1.2.6 for Linux** (64-bit Intel/AMD, glibc 2.31 or later; tested on Ubuntu 26.04): [.deb](https://github.com/sikandervsn/cuba/releases/latest/download/Cuba-Linux-x64.deb) for Ubuntu, Debian and Mint (`sudo apt install ./Cuba-Linux-x64.deb`), or [.tar.gz](https://github.com/sikandervsn/cuba/releases/latest/download/Cuba-Linux-x64.tar.gz) for any distribution (unpack, then `./install.sh`; no root). Copies from the `.tar.gz` update themselves; with the `.deb`, Cuba says when a new version is out.

Fusion is an 8.5 GB download and asks for 8 GB of RAM; SolidWorks asks for 16 GB of RAM and a certified graphics card; the FreeCAD installer is 428 MB (published requirements, December 2026).
Cuba: **28 MB installer, 52 MB installed, about 230 MB of RAM** with the six-part robot arm open, integrated graphics, no account, works offline.
How it compares and what comes next: **[docs/COMPARISON.md](docs/COMPARISON.md)**. Website: **[cubacad.pages.dev](https://cubacad.pages.dev)** (source in [`website/`](website/)). Security: [SECURITY.md](SECURITY.md).

## Cuba
```bash
cuba                                 # open the window (also: cuba part.cuba / model.stl / model.step)
cuba run examples/f450_frame.json    # headless: JSON list of commands, prints the result
cuba mcp                             # MCP server, one tool "cuba":  claude mcp add cuba -- cuba mcp
cuba agent-guide                     # the guide for AI agents (also AGENT_GUIDE.md, website /llms.txt)
```
Build from source:
```bash
cd studio && cargo build --release   # target/release/cuba
cargo build --profile fast           # while developing: full-speed code, rebuilds in seconds
# Linux packages, from any system: node packaging/linux/pack.js <built cuba> <output folder>
# installer: CUBA_PAYLOAD=<folder with cuba.exe> cargo build --release --bin cuba-setup --features setup
```
- **Layout** like other CAD tools: File menu, ribbon tabs SKETCH · SOLID · MODIFY · INSPECT · ASSEMBLE with labelled tool buttons, Browser (left), Properties (right), Timeline (bottom). Shortcuts: L line, R rectangle, C circle, P polygon, T trim, D constrain, E extrude, F fillet, Q push/pull, H hole, M measure, Ctrl+S save. File › Open also runs the JSON example scripts.
- **Sketch** on XY/XZ/YZ at any offset, or **on a face** (click a flat face): line (polyline with tangent arcs, key A), rectangle, circle, polygon, slot, spline (smooth curve through clicked points)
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
- **Parametric timeline**: click any step to edit its numbers, suppress, delete, **reorder** (▲/▼; a step can never move above the sketch it uses); undo/redo (Ctrl+Z/Y). The solid after every step is cached, so editing a late step replays only from there; scripts replay once at the end and batch consecutive cuts into one boolean; the exact volume runs on its own thread while the part is meshed. Big designs open in the background.
- **Files**: `.cuba` (JSON), STL and 3MF import (Bambu/Prusa multi-file 3MF too; meshes open instantly and become editable solids on the first edit), STEP/IGES import (exact round trip), STEP export (other CAD), STL and 3MF export (3D printing; 3MF keeps each part as its own object). Material + live mass/volume.
- **Math in every number field**: `25.4*2`, `(40-6)/2`, `1.5in`, `sqrt(2)*10`, `pi`.
- **Mass properties**: volume, surface area, mass, centre of mass, bounding box (Inspect › Mass; also in `info`).
- **Crash recovery**: the design is autosaved every minute; after a crash Cuba offers to restore it.
- **Drawings**: A4 SVG sheet with front/top/right/iso views, hidden lines dashed, overall dimensions, scale and title block.
- **Section view**: cut the model open along X, Y or Z with a slider; cut faces show red inside.
- **Select faces, edges and vertices**: click them on the part (Shift or Ctrl adds, Shift+drag takes a window), with a filter for each kind. Properties shows area, length, radius, position, and the distance or angle between two; Fillet, Chamfer, Push/pull, Shell, Draft, Delete face and Sketch on face work on what is selected.
- **Measure**: distance between two clicked points (snaps to corners, shows dx/dy/dz) and face area.
- **Robot arm**: `examples/robot_arm.json` builds a six-axis industrial robot arm (ribbed steel base, turntable with motor, windowed upper arm, forearm with rear motor, wrist fork, two-finger gripper): 6 parts, 64 features, 79 commands, 31.6 kg, no interference, in about 1.5 s on an i7-12700H laptop. It is generated by `examples/make_robot_arm.js`; `examples/pack_mesh.js` packs its parts for the website viewer.
- **Real-world test**: `examples/interceptor_drone.json` rebuilds a 4-part bayonet-locked drone frame (237 commands: ogive nose, battery rails, trussed arm hub with motor pads, skirt) in about 20 s; every part matches the reference STLs within 0.25 % of volume with identical bounding boxes.
- **F450 quad frame**: `examples/f450_frame.json` builds a 450 mm X-quad (bottom plate with battery-strap slots, top plate with a 30.5 mm FC pattern, 4 hollow tapered arms with 16/19 mm motor mounts) as a 6-part assembly in about 2.5 s; 238 g in nylon, no interference.
- **Command palette** (Ctrl+K): type any command (fillet, export STEP, view top) and press Enter. **Open recent** in the File menu.
- **Views**: Iso/Top/Front/Right buttons and keys 0/1/3/7, perspective or orthographic (true-scale) with 5, fit, orbit/pan, zoom to the mouse. Beginner hints on every tool.
- **Pictures for agents**: the `render` command saves a shaded PNG of the design from any view, so an AI agent can look at what it built.
- **Safe MCP server**: `cuba mcp` only reads and writes files inside the folder it starts in (`--root <folder>` to choose it, `--any-path` to lift the limit).
- **Viewport** on the GPU (OpenGL 3.3): real depth buffer, 4× anti-aliasing, smooth shading within faces, crisp edges, per-pixel section clipping. Drag files onto the window to open them.
- The B-rep kernel is SolidCraft's (pure Rust, MIT/Apache), linked as a library: 85 crates, not the full app's 671.

**Continuing this project? Start with [docs/HANDOFF.md](docs/HANDOFF.md).**

## Roadmap
1. Persistent face/edge names, named parameters, sketch on angled faces, reference planes.
2. Drawings with sections, tolerances and BOM; more mates; standard parts library.
3. macOS installer, browser (WASM) build. Full list: [docs/COMPARISON.md](docs/COMPARISON.md).

## Cuba Sim (upcoming)
The voxel FEA prototype (static stress, steady heat, modal) is at the repo root: `cargo build --release` → `target/release/cuba-sim`, `cuba-sim run spec.json`, `tests/validate.sh`
(cantilever tip deflection 0.2006 mm vs 0.2016 theory, 1st mode 813.5 Hz vs ~810, ΔT 100.0 °C vs 100). It is the starting point for Cuba Sim, a separate app with real 3D and 2D simulation.

## Licence
Cuba is free to download and use for any purpose, personal or commercial, under the [Cuba License 1.0](LICENSE).
You may read the source and build it for your own use, but not copy, redistribute, modify or resell it.
Designs you make with Cuba are yours. Third-party components keep their own licences:
[THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) (regenerate with `node scripts/third-party-licenses.js`, also shown by `cuba licenses`).
Versions published before this licence stay under MIT OR Apache-2.0.
