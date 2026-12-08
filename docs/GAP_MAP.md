# Where Cuba lags the big CAD tools (gap map, 8 Dec 2026)

Compared against SolidWorks, Fusion, Onshape, Creo/NX/CATIA and FreeCAD: what engineers expect for everyday and complex parts.
Part 1 is measured: 21 test parts in `tests/stress/` run through Cuba 1.0 (`sh tests/stress/run.sh`). Part 2 lists features Cuba doesn't have at all.

## Part 1: what broke in testing

| # | Problem | Evidence | Severity |
|---|---|---|---|
| 1 | **Fillet "all edges" fails on any part with a curved face.** It also tries to round smooth seams (cylinder, sphere, spline and tangent edges) and stops with "nothing to round". The big tools skip those edges. | 8 of 21 parts (t01, t08, t11, t16, t17, t18, t19, plus t13-type parts once they have curves) | High: the most-used finishing step |
| 2 | **Patterns copy the whole body, so a cut can't be patterned.** A flange with a hole, patterned 24 times, ends up with **no holes and no error**: the rotated copies fill the hole back in. The big tools pattern features (holes, cuts, bosses). | t21: volume equals the solid disc | High: silent wrong geometry |
| 3 | **Editing an early step breaks later fillets and holes.** Edges and faces are picked by a point in space; when the part grows, the point misses and the fillet fails. The big tools track edges by identity ("topological naming"). | t14: box made 10 mm longer, so its fillet fails | High: breaks the promise of parametric |
| 4 | **Slow on heavy parts.** Most parts rebuild in 0.2–0.6 s, which is great, but: | | Medium |
| | sweep along a 3-turn helix | t06: **73 s** | |
| | plate with 400 holes | t12: **25 s** | |
| | shell of a loft / of a filleted box | t20: 5 s, t03: 3 s | |
| 5 | Fillet larger than the part allows gives a clear message with the largest radius that fits. | t15 | OK, matches the big tools |

Passed cleanly: lofts (rect→circle, 3 sections), revolved and shelled vase, draft + fillet, coplanar unions + fillet, junction fillet cylinder/box, torus − sphere, complex arc profile + fillet.

## Part 2: what Cuba doesn't have

**Sketcher**
- Smart dimension placed and typed on the canvas (today it's a side-panel button)
- Automatic relations while drawing (snap horizontal, vertical, coincident, tangent)
- Construction lines and centrelines
- Projecting or converting a part's edges into a sketch, and intersection curves
- Sketch mirror, sketch pattern, 3-point arc, ellipse, point, text
- Global variables and equations shared across sketches and features
- 3D sketches and helix curves as paths; spline handles and curvature control

**Solid features**
- Feature patterns (pattern a hole or cut, not the whole body), pattern along a curve, and pattern at sketch points
- Extrude end conditions: through all, up to a face, up to a body, offset from a face; thin-wall extrude
- Rib, wrap and emboss (text on curved faces)
- Variable-radius fillets, face fillets, full-round fillets
- Sweep along a sketched spline with guide curves; loft with guide curves and end tangency
- Reference geometry: planes at an angle or offset from a face, through 3 points or at the mid-plane; axes; points
- Multi-body management: keep, combine and subtract bodies, with a bodies list

**Surfaces** (none today). Consumer shapes such as a drone canopy, a mouse or a bottle need: boundary, fill, loft and sweep surfaces; knit; thicken; trim; zebra and curvature analysis.

**Assemblies and drawings**
- Assemblies have only planar and concentric mates: no distance, angle, gear or limit mates, sub-assemblies, exploded views or bill of materials.
- Drawings are an automatic 4-view SVG only: no section or detail views, editable dimensions, tolerances, title block or PDF/DXF export.

## Where Cuba already wins

- **Size:** a 26 MB download.
- **Speed:** opens in under a second, and most test parts rebuild in under 0.4 s.
- **Built for AI agents:** every action is a JSON command.
- **No account needed.**

## Suggested order

1. **Fix what testing found (Part 1).** These are real bugs in the shipped 1.0:
   - fillet all edges
   - feature patterns
   - stable edge references
   - the 73 s sweep and 25 s holes cases
2. **Professional sketcher:**
   - on-canvas smart dimension
   - auto-relations
   - construction geometry
   - projecting edges
   - mirror and pattern in sketches
   - variables
3. **Everyday solid features:**
   - extrude end conditions
   - reference planes
   - rib
   - multi-body
4. **Surfaces**, for complex shapes.
5. **Assemblies and drawings.**
