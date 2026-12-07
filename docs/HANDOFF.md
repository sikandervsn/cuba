# Cuba — full project handoff (2026-12-06)

Written for the next Claude Code session, which continues this project on a new device.
Read this first, then `README.md`, `docs/design.md`, and the code in `src/`.

> **Update 2026-12-07 (Cuba 1.1):** simulation was removed from the Cuba app (no Simulate tab, no `simulate` command, the installer no longer ships `cuba-sim`). It will return as a separate product, **Cuba Sim**. The voxel solver at the repo root (`src/`, binary `cuba-sim`) is its prototype. Sections below that describe simulation inside Cuba are history. Current review and roadmap: `docs/CRITIQUE.md`, `docs/COMPARISON.md`; launch plan: `docs/LAUNCH.md`.

---

## 1. What the owner wants (in their words, summarized)

- A **revolutionary, extremely lightweight professional 3D CAD tool** — "Fusion 360, but tiny", in **Rust**.
- Inspiration: **Forma** (github.com/wrong-nebula/forma), a ~1.7 MB pure-Rust rewrite of headless Blender's
  modeling for AI agents (GPL-3.0, mesh-only, no GUI, CLI + MCP + WASM).
- Must run on **very cheap hardware** (old laptops, Raspberry-Pi-class, weak/no GPU).
- Must be **easy for AI agents** (Claude etc.) to drive on a laptop (MCP server, CLI).
- Must have **nearly all professional capabilities** (real parametric CAD, not meshes) **plus simulation**.
- New in the latest request: **a GUI too** — interactive, beginner-friendly, attractive enough that
  people on the internet adopt it. (Forma has no GUI; Cuba should.)
- Name: **Cuba**. Owner wants commits to show on their GitHub profile (see §8).
- Owner prefers minimal token use and acting rather than long discussions.

## 2. Research findings (why the architecture is what it is)

| Option looked at | Finding |
|---|---|
| Forma | Mesh/polyhedral only (STEP export is faceted), GPL-3.0. Good model for "tiny + agent-first", wrong kernel for CAD. |
| **SolidCraft** (github.com/tangency-labs/solidcraft) | Clean-room Fusion-360-like parametric CAD in **pure Rust**, **MIT OR Apache-2.0**, own B-rep kernel `solidcore`, own sketch constraint solver, egui+wgpu GUI (desktop + browser/WASM), CLI, **MCP server**. Huge feature list: sketches+constraints, extrude/revolve/sweep/loft/fillet/chamfer/shell/draft/thread, surfaces, sheet metal, assemblies+joints, motion studies, partial drawings, STEP/IGES/STL/3MF/DXF I/O. **No FEA**. Self-described "early but usable for simple parts"; 75/76 reference parts match. This is the "reverse engineering repo" the owner meant. |
| OpenCascade (OCCT) via Rust (`cadrum`, `opencascade-rs`) | Most robust fillets/booleans, but C++ and ~20–30 MB statically linked; slow to build. Kept as a **fallback kernel idea** behind SolidCraft's `kernel-api` trait, not used yet. |
| `truck`, Fornjot (pure-Rust kernels) | Lighter but fillets/shell weak — not professional-grade. |
| Constraint solvers | SolidCraft has its own; alternatives `slvs` (SolveSpace, GPL) and PlaneGCS (LGPL, C++). Not needed. |
| Meshing for FEA | TetGen is AGPL (avoid). Netgen (LGPL) is the quality upgrade path. Current: own voxel mesher. |

Decisions taken with the owner:
1. Real parametric CAD (B-rep), not meshes → rules out building on Forma.
2. Owner first said "Rust + OpenCascade"; after research the owner approved **Option A: build on SolidCraft**
   (pure Rust, permissive license, already has most features + MCP) and spend our effort where nothing
   exists yet: **simulation** and **lightness for cheap hardware**. OCCT stays a possible fallback.
3. Do **not** reverse-engineer Autodesk binaries or copy Fusion's name/branding/look (license + legal).
   SolidCraft's README says it's clean-room; keep Cuba original in branding.

## 3. What exists now

### Repo `sikandervsn/cuba` (this repo, default branch `main`)
- `src/main.rs` — CLI + spec parsing + analyses orchestration + standalone MCP server.
- `src/fem.rs` — matrix-free FEA on uniform voxel hex8 meshes:
  - one element stiffness matrix for the whole mesh (all voxels identical) → tiny memory;
  - **Wilson/Taylor incompatible modes**, statically condensed once → no shear locking in bending;
  - stress recovered at element **corners** (internal modes recovered) → surface stresses;
  - Jacobi-PCG; multithreaded apply via per-thread buffers (`par_apply`);
  - thermal (steady conduction), modal (inverse iteration + M-orthogonal deflation, lumped mass).
- `src/mesh.rs` — binary/ASCII STL reader, ray-parity voxelizer, `box:LX,LY,LZ` primitive.
- `src/render.rs` — CPU rasterizer → PNG (own zlib-stored encoder, CRC/Adler), colour bar, exaggerated deformation.
- `src/cad.rs` — **Cuba integration with the CAD engine**:
  - finds engine: `$CUBA_CAD`, else `solidcraft-cli` beside `cuba`, else on PATH;
  - `cuba mcp` = **one MCP server**: spawns `solidcraft-cli mcp --headless`, proxies JSON-RPC both ways,
    injects the `fea_simulate` tool into the engine's `tools/list`, answers `fea_simulate` calls locally;
    falls back to simulation-only MCP when no engine is found;
  - `cuba cad <args>` passes through to the engine.
  - Tested with a mock engine (`tools/list` merge and local call work). **Not yet tested with the real engine.**
- `tests/validate.sh` — closed-form validation. Results (all pass):
  cantilever tip deflection 0.2006 vs 0.2016 mm; bending stress 60.8 vs ~60 MPa (away from supports);
  1st frequency 813.5 vs ~810 Hz; thermal ΔT 100.0 vs 100 °C; cylinder STL stretch 7.84e-4 vs 7.96e-4 mm.
- Size: `cuba` release binary **~0.7 MB**, ~15 MB RAM on 10k elements, one dependency (`serde_json`).
- `cad/solidcraft-lite.patch` — the lite-engine change (same as fork commit `447177299e1d`), for reference/reapply.
- `scripts/setup-cad.sh` — clones the fork's `lite` branch into `cad/solidcraft` and builds the lite CLI.
- Units everywhere: mm, N, MPa, tonne/mm³, s, W, °C, Hz. Spec format: run `cuba` with no args.

### Fork `sikandervsn/solidcraft`, branch `lite` (commit 447177299e1d)
Makes the heavy parts optional so a headless engine builds without them:
- `solidcraft-cli` features: `gpu` (wgpu snapshots/MCP screenshots/GPU renders), `plugins` (wasmtime);
  both in `default`; `--no-default-features` = lite. GPU call sites in `apps/solidcraft-cli/src/lib.rs`
  and `render.rs` are `#[cfg(feature = "gpu")]`; lite returns a clear "no GPU in lite build" error.
- `solidcraft-mcp`: GPU viewport moved to dev-deps; new `plugins` feature (default on).
- Workspace `solidcraft-engine` dep is `default-features = false`; `ui-egui`, `gpu`, `apps/solidcraft`,
  `apps/solidcraft-web` enable `plugins` explicitly, so the full app is unchanged.
- `[profile.lite]` (fat LTO, 1 codegen unit, strip) and `docs/lite.md`.
- Effect: CLI dependency graph **671 → 544 crates**; wgpu and wasmtime gone.
- **UNVERIFIED: the lite build never finished compiling** — it was killed three times by session
  restarts (~150 crates compiled, no errors so far). First job on the new device: run
  `scripts/setup-cad.sh` in a persistent terminal and fix any compile errors (likely spots: code in the CLI
  or mcp crate that references `solidcraft_engine::plugin` items only present with `plugins`, or GPU
  types used outside the gated sites).
- Still pulled in by the engine itself and worth gating next: `ureq` (HTTP), `naga` (via `craft-plugin`),
  `image` codecs, `cadmpeg` (FreeCAD/Rhino/USD importers).
- Note: commits on a fork don't count on the owner's GitHub contribution graph; that's why the patch
  is mirrored into this repo.

## 4. Why it was built this way (key engineering choices)

- **Separate small simulator process instead of editing SolidCraft's engine**: SolidCraft is ~5M lines
  incl. vendored code and 671 crates; integrating deep would cost huge build time/tokens. STL export
  (`file.export_stl`) is the clean seam. The MCP proxy gives the agent a single server anyway.
- **Voxel hex8 + matrix-free**: identical elements → one 24×24 matrix, O(elements) memory, trivially
  parallel, robust meshing of any closed STL. Trade-off: stair-stepped boundaries (curved-surface stress
  ~10–15 % high; raise `resolution`). Upgrade path: Netgen tets or octree refinement near surfaces.
- **Incompatible modes** fixed hex8 bending locking (deflection error went from large to 0.5 %).
- **No GPU anywhere in Cuba**: PNG previews via CPU rasterizer so agents can "see" results on any machine.
- Corner-stress + "away from supports" metric because fully-fixed supports create singular peaks.

## 5. Problems hit (so you don't repeat them)

- **Long builds die with the session.** Background builds run by the agent were killed on session end
  three times. Run SolidCraft builds in a terminal tab / tmux the user keeps open.
- SolidCraft pins Rust **1.99.1** (`rust-toolchain.toml`); rustup installs it automatically.
- `pkill -f "<pattern>"` inside a bash tool call also killed the tool's own shell — use `pgrep` + `kill PID`.
- GitHub: no `gh`/SSH on the old laptop; the owner installed `gh` via apt and logged in (`gh auth login`).
  The agent was not allowed to download/install `gh` itself.
- Commit identity: `git config --global user.email 292755679+sikandervsn@users.noreply.github.com`,
  `user.name sikandervsn` — needed for commits to show on the owner's profile. Set this on the new device.

## 6. Owner's new direction (from the prompt given to you)

Before building, analyse the problems of current CAD software and propose a direction. Requirements:
tiny size and specs, nearly all pro capabilities, **an interactive, beginner-friendly GUI**, very attractive
to internet users, all in Rust.

Facts that should shape that discussion:
- Problems with incumbents: Fusion/SolidWorks/CATIA/NX are GBs to install, need discrete GPUs, are
  Windows/cloud-locked, subscription-priced, slow to start, hard for beginners, and closed to scripting by
  AI agents. FreeCAD is free but heavy (Qt+OCCT+Python, ~1 GB) with a steep learning curve.
  Onshape needs a browser + always-online. None ship built-in, agent-friendly simulation that runs on cheap hardware.
- SolidCraft **already has a GUI** (egui + wgpu, desktop + browser). Cuba's GUI could be: (a) SolidCraft's GUI
  re-skinned/simplified with a beginner mode + Cuba simulation panel, or (b) a new lean egui GUI on the
  `glow`/OpenGL-ES backend (runs on old iGPUs and Raspberry Pi) talking to the same command registry.
  wgpu needs Vulkan/Metal/DX12/GL — check what it falls back to on weak hardware before deciding.
- SolidCraft is a moving upstream (very active). Decide: track it as an upstream (fork + periodic rebase)
  vs. vendor a snapshot. Its `kernel-api` trait allows swapping in OCCT later for hard fillets.
- Measure before claiming "tiny": the lite CLI's size/RAM is still unknown (see §3). Forma's headline
  numbers (1.7 MB, 6–14 MB RAM) are the bar people will compare against; a GUI CAD at ~10–30 MB that runs
  on a Pi would still be a strong story vs. multi-GB incumbents.
- Viral hooks worth considering: single-file download, opens in <1 s, runs in the browser (WASM),
  "design → simulate → print" in one app, AI copilot via MCP, beginner templates.

## 7. Next steps (suggested order)

1. On the new device: `git config` identity (§5), `git clone https://github.com/sikandervsn/cuba`,
   `cargo build --release`, `tests/validate.sh`.
2. `scripts/setup-cad.sh` in a persistent terminal; fix compile errors on the fork's `lite` branch;
   measure binary size + RAM (`/usr/bin/time -f %M`); record in README.
3. End-to-end test via `cuba mcp` with the real engine: create a part, `file.export_stl`, `fea_simulate`.
4. Gate `ureq`, `naga`, `image`, `cadmpeg` in the engine for a smaller lite build.
5. Then the owner's new direction: GUI plan (see §6), discussed with the owner before building.
6. Simulation upgrades: Netgen meshing, buckling, convection, multi-material, contact.

## 8. Accounts and repos

- Owner GitHub: `sikandervsn`. Repos: `sikandervsn/cuba` (this, public),
  `sikandervsn/solidcraft` (fork of tangency-labs/solidcraft; work on branch `lite`).
- Commits to `cuba` `main` count on the owner's profile; fork commits don't.
- End commit messages with: `Co-Authored-By: Claude <noreply@anthropic.com>` (or the model in use).
