# Cuba

**An extremely lightweight professional 3D design tool with built-in simulation — for people and AI agents.**

Cuba = parametric CAD (sketches, constraints, extrude/revolve/loft/sweep, fillet/chamfer/shell, assemblies,
sheet metal, STEP/STL/3MF) from the lite [SolidCraft](https://github.com/tangency-labs/solidcraft) engine
+ Cuba's own simulator (stress, thermal, vibration). One command, one MCP server, no GPU required.

| Part | Size | Status |
|---|---|---|
| `cuba` (simulation + unified MCP + launcher) | ~0.7 MB, ~15 MB RAM | working, validated |
| CAD engine (`solidcraft-cli`, lite build: no GPU stack, no plugin JIT) | measuring | [fork, `lite` branch](https://github.com/sikandervsn/solidcraft/tree/lite) |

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
3. A tiny GUI that runs on old/integrated graphics.

---

## Simulation (`cuba run`, MCP tool `fea_simulate`)
Analyses: **static stress** (displacement, von Mises, safety factor), **steady thermal**, **modal** (natural frequencies).
Output: JSON for the agent + optional PNG picture (software-rendered).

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
