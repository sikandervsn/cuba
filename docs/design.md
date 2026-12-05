# solidsim — design (2026-12-06)

## Why
A Fusion-360-like workflow small enough for very cheap hardware and easy for an AI to drive.
SolidCraft (tangency-labs/solidcraft, MIT/Apache, pure Rust, MCP) already covers parametric
modeling but has no FEA. solidsim adds simulation as a separate tiny tool.

## Approaches considered
- A. Build on SolidCraft, add simulation + lite builds (chosen).
- B. Own Rust + OpenCascade CAD from scratch (months; ~20-30 MB).
- C. Hybrid, own app on SolidCraft's solver + OCCT fallback.

## Design
- Pipeline: SolidCraft (`file.export_stl`) -> STL -> solidsim -> JSON results + PNG.
- Mesher: voxelize STL (ray parity per column) into uniform hex8 elements. All elements are
  identical, so one element matrix serves the whole model: matrix-free, tiny memory.
- Solver: Jacobi-preconditioned CG. Analyses: linear static (displacement, von Mises,
  safety factor), steady thermal (fixed temps + heat input), modal (inverse iteration
  with M-deflation, lumped mass).
- Units: mm, N, MPa, tonne/mm^3, s. Material presets + custom.
- Interfaces: `solidsim run <json|file>` and `solidsim mcp` (stdio MCP, one `simulate` tool).
- Output PNG: software rasterizer, no GPU.
- Deps: serde_json only.

## Known limits (left for later)
Voxel staircase boundaries (stress at curved surfaces/sharp corners is approximate),
linear only, single material, no contact, no Netgen-quality tet mesher yet, no GUI.
