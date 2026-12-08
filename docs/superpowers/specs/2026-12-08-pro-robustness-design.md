# Pro robustness fixes: design (8 Dec 2026)

**Why:** Cuba 1.0 gives broken or wrong results on everyday parts that SolidWorks, Fusion and Onshape handle routinely (see `docs/GAP_MAP.md`, `tests/stress/`). Professionals drop a tool that silently gives wrong geometry. Fix these before adding features.

**Where:** only `D:\Cuba\cuba-pro`, on branch `pro`. Nothing is pushed and no Store update goes out until the owner has tested it.

**Goals:**
- All 21 stress parts build without the failures found, or fail with a clear message where the big tools fail too.
- Old `.cuba` and JSON files open and build exactly as before.

**Non-goals:** new sketcher features, surfaces, assemblies (later phases).

**Anti-goals:**
- A fix that changes the shape of an existing saved design.
- A fallback that rounds the wrong edge without saying so.

## Fixes

1. **Fillet / chamfer "all edges":** skip smooth edges, using the kernel's `smooth_picks`. Explicitly picked smooth edges still error.
2. **Feature patterns:** `Pattern`, `CircularPattern` and `Mirror` get `features: [indices]`.
   - Each listed feature's own tool body is transformed and applied with that feature's op (Join/Cut/Intersect).
   - Empty list = today's whole-body behaviour, so old files are unchanged.
   - The GUI creates new patterns with the last solid feature.
3. **Stable edge and face picks:** picks keep their point (old files) and gain a name built from the kernel's exact face history, roughly "edge between face A of feature n and face B of feature m".
   - On rebuild, the name is resolved first.
   - If the name finds nothing, use the nearest edge with the same direction and neighbouring-face normals, and report a warning on that feature.
   - If both fail, error as today.
4. **Speed:**
   - Sketch regions with many holes: extrude the outer outline, then cut all holes in one batched boolean, if timing proves it faster.
   - Sweep paths: send smooth paths to the kernel as few curve spans instead of many joined line pieces.
   - Keep a change only if it gives the same volume within 0.1 % and is measurably faster.

## Approaches considered for (3)

- **A. History names (picked, as the primary):** the professional behaviour, and the most work.
- **B. Nearest-match fallback:** cheap, but can pick a wrong look-alike edge. Used only as a warned fallback.

**Picked:** A with B as the fallback (owner approved, 8 Dec).

## Left to the builder

- The exact name format.
- How a feature's tool body is extracted for patterns.
- Whether the speed fixes live in Cuba or need the local kernel copy. If the kernel needs changing, point `studio/Cargo.toml` at `cad/solidcraft` in this copy only.
