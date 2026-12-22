# Cuba — guide for AI agents

Cuba is a lightweight parametric CAD (B-rep solids, assemblies, drawings) that an agent drives with JSON.
Everything the GUI does is a JSON command, so whatever you build opens in the Cuba window for a person to keep editing.
Print this guide with `cuba agent-guide`. Units: **mm** and **degrees**.

## 1. Connect

| How | Command |
|---|---|
| MCP (Claude Code) | `claude mcp add cuba -- cuba mcp` |
| MCP (Claude Desktop / Cursor / any client) | `{"mcpServers": {"cuba": {"command": "cuba", "args": ["mcp"]}}}` |
| CLI, one shot | `cuba run design.json` (prints the final state as JSON) |
| Open in the GUI | `cuba design.json` or `cuba part.cuba` (also `.stl .3mf .step .igs`) |

The MCP server exposes one tool, `cuba`, taking `{"commands": [...]}`. The document persists between calls in one session.
File paths (`save`, `load`, exports, `render`, `import_part`) must stay inside the folder the server was started in; anything outside is refused. Start it with `cuba mcp --root <folder>` to choose that folder, or `cuba mcp --any-path` to allow any path.

## 2. Fastest way to work

1. **Send a whole part per call.** Commands in one call run in batch mode: nothing is meshed until the end, and runs of consecutive `Cut` features are merged into one boolean. One call with 200 commands is far faster than 200 calls.
2. **Ask for `info` only at the end** (it is returned automatically). Every reply carries `volume_mm3`, `bbox_mm`, `mass_kg`, `area_mm2`, `center_of_mass_mm`, `bodies` (separate solids), per-part errors and the feature list. Use these to verify instead of exporting.
3. **Prefer primitives** (`Box`, `Cylinder`, `Sphere`, `Torus`) over sketch+extrude when the shape is a primitive. `Box.rot` and `Cylinder.dir` place them in any orientation.
4. **Holes inside a sketch outline are cut automatically**: one `Sketch` with an outline plus circles, then one `Extrude`, is a plate with holes in a single feature.
5. **Repeat with patterns**, not copies: `CircularPattern`, `Pattern`, `Mirror`. Give `features: [step indices]` to repeat just those steps (a patterned hole or cut stays a hole); leave it out to copy the whole part so far.
6. **Build in place, then rotate everything once** with `Move{at, rot}` (e.g. build an arm along +X, then `Move` it onto a diagonal).
7. **Multi-part products**: `set_part` (rename part 0), then `add_part` per extra part. Parts are modelled in world coordinates; `interference` reports any overlap volume per pair.
8. **Check against a reference** with volume and bounding box; within 0.1–0.3 % is a match for tessellated references.
9. **Errors don't abort the design**: a failed feature is reported as `feature N: reason` and later features still run. Fix that feature with `edit{index, feature}` instead of rebuilding.
10. **Edits keep fillets and face picks**: after a build, picked edges and faces get `names` (what they are, e.g. `F0.f0|F0.f4`), so editing an earlier step finds the same edge again. If one can't be found, the step's `warning` says Cuba used the nearest one: check it.

## 3. Coordinates and sketch planes

| Plane | sketch x → | sketch y → | `offset` moves along |
|---|---|---|---|
| `XY` | +X | +Y | +Z |
| `XZ` | +X | **−Z** | +Y |
| `YZ` | +Y | +Z | +X |

* `Revolve` spins about the sketch Y axis (for an `XZ` sketch that is the world Z axis); `axis_x: true` uses the sketch X axis.
* Feature indices are **0-based within the active part** and reset at each `add_part`.
* `Extrude.sketch`, `Revolve.sketch`, `Loft.sketches`, `Sweep.sketch` refer to earlier `Sketch` features by index.

## 4. Commands

`add{feature}` · `edit{index,feature}` · `delete{index}` · `suppress{index,off}` · `reorder{index,to}` (move a step; refused if it would come before the sketch it uses) · `undo` · `redo` · `new`
`material{name}`: steel, stainless, aluminum, titanium, copper, pla, petg, abs, nylon
`save{path}` (.cuba) · `load{path}` · `export_stl{path}` · `export_step{path}` · `export3mf{path}` · `export_drawing{path}` (A4 SVG, 4 views, dimensions)
`render{path, view, size}`: PNG picture of the design, so you can look at what you built. `view`: iso (default), top, bottom, front, back, left, right; `size` 64–1024 px (default 800)
`info` · `interference`
Parts: `add_part{name}` · `select_part{index}` · `set_part{index,name,at,rot,fixed,hidden}` · `copy_part{index}` · `delete_part{index}` · `import_part{path}` (.cuba, .step, .igs, .stl, .3mf; every solid in it becomes a part)
Mates: `add_mate{mate}` · `edit_mate` · `delete_mate`; `Planar{a,fa,b,fb,offset,flip}`, `Concentric{a,fa,b,fb}` (fa/fb = a point on the face, part coordinates).

## 5. Features (`"type"`)

| Feature | Fields |
|---|---|
| `Sketch` | `plane` XY/XZ/YZ, `offset`, `shapes`, `constraints` (may be `[]`); optional `frame {origin, normal, x?}` puts it on any plane in space (overrides `plane`); optional `frame.through [[p1],[p2],[p3]]` = plane through 3 points; optional `construction [i…]` = shape indices that are guides only (not part of the profile). Note: on XZ, sketch Y runs along −Z |
| shapes | `Rect{x0,y0,x1,y1}` `Circle{cx,cy,r}` `Polygon{cx,cy,r,n}` `Slot{x0,y0,x1,y1,r}` `Spline{pts,closed}` `Poly{pts,bulge,closed}` (bulge per side = tan(arc sweep/4), 0 = line) |
| `Extrude` | `sketch, distance, symmetric, op` (op: Join, Cut, Intersect); optional `taper_deg` (+ narrows, − widens; not with symmetric), `through_all: true` (goes right through the part; sign of `distance` picks the side), `thin` (wall thickness along the sketch lines; open polylines work) |
| `Revolve` | `sketch, axis_x, angle_deg, op` |
| `Sweep` | `sketch, path [[x,y,z]…], bend, twist_deg, scale, op` |
| `Loft` | `sketches [i, j, …], op` |
| `Coil` | `sketch, origin, axis, pitch, turns, op` (springs, threads) |
| `Box` | `corner, size, rot [rx,ry,rz] (about the corner), op` |
| `Cylinder` | `base, axis X/Y/Z or dir [x,y,z], radius, height, op` |
| `Sphere` / `Torus` | `center, radius` / `center, major, minor`, `op` |
| `Hole` | `at, axis, diameter, depth, thread M2…M24, kind{style: Simple, Counterbore{head_d,head_depth}, Countersink{head_d,angle_deg}}`; optional `dir [x,y,z]` = axis at any angle (points out of the part, like `axis`) |
| `Fillet` / `Chamfer` | `radius` / `distance`, `edges` = points on the edges (`[]` = all sharp edges); Chamfer `distance2` = unequal setback on the second face |
| `VariableFillet` | `edge` (point on one straight edge), `start` (the end where position 0 is), `radii [[pos 0..1, r], …]` (at least the two ends; one may be 0), `smooth` |
| `SurfaceLoft` | `sketches [i, j, …]` (first shape of each; open curves allowed), `thickness`, `symmetric`, `op`: a thin skin through the curves (canopies, hulls). Closed sections of different shapes may not thicken: use Loft + Shell for those ducts |
| `Thread` | `at` (centre of the end where it starts), `dir` (into the part), `thread` (any catalogue thread: `M10`, `M8x1`, `1/4-20 UNC`, `G 1/2`, `Tr20x4`, `M16xPh3P1.5`) or `diameter`+`pitch`, `length`, `internal`: a real modelled thread; external on a shaft of the major diameter, internal in a hole drilled at the tap size (Hole with the same `thread`). Taper and left-hand threads are refused |
| `Boss` | screw boss for plastic parts: `at` (top centre), `axis`/`dir`, `height` (down to the floor), `outer_d`, `hole_d`, `hole_depth` (0 = full), `draft_deg`, `ribs` (gussets, 0–12), `rib_thickness` (0 = auto) |
| `Rib` | `sketch` (an open line), `thickness`, `flip`: a wall from the sketch plane into the part, clipped to the part's outer box |
| `Dome` | `face` (point on it), `height`, `spherical` |
| `PathPattern` | `path [[x,y,z]…]`, `count`, `align`, `features`: copies evenly along the path |
| `Scale` | `factor [x,y,z]`, `center` |
| `Shell` | `thickness, open` = points on faces to remove |
| `Pattern` / `CircularPattern` / `Mirror` | `count, step` / `count, axis, angle_deg` / `plane`; optional `features` (steps to repeat); Pattern also takes `count2, step2` for a grid (rows × columns) |
| `Move` | `at, rot` (whole part so far: rotate about the origin, then shift) |
| `PushPull` · `Draft` · `DeleteFace` · `Split` | face edits (points on faces) |
| `Import` | `path` (.step .stp .igs .iges .stl .3mf), `op` |
| `SheetMetal` | `sketch` (open Poly = sheet midline), `thickness, bend_radius, width, k_factor` (info gives `flat_length_mm`) |

Imported STL/3MF meshes open instantly as mesh bodies; the first feature that edits them turns them into real solids (closed meshes only).

## 6. Example: plate with four holes and a boss

```json
[{"cmd":"material","name":"aluminum"},
 {"cmd":"add","feature":{"type":"Sketch","plane":"XY","offset":0,"constraints":[],"shapes":[
   {"shape":"Rect","x0":-40,"y0":-30,"x1":40,"y1":30},
   {"shape":"Circle","cx":-32,"cy":-22,"r":2.5},{"shape":"Circle","cx":32,"cy":-22,"r":2.5},
   {"shape":"Circle","cx":-32,"cy":22,"r":2.5},{"shape":"Circle","cx":32,"cy":22,"r":2.5}]}},
 {"cmd":"add","feature":{"type":"Extrude","sketch":0,"distance":5,"symmetric":false,"op":"Join"}},
 {"cmd":"add","feature":{"type":"Cylinder","base":[0,0,5],"axis":"Z","radius":10,"height":12,"op":"Join"}},
 {"cmd":"add","feature":{"type":"Hole","at":[0,0,17],"axis":"Z","diameter":8,"depth":17,"thread":"","kind":{"style":"Simple"}}},
 {"cmd":"add","feature":{"type":"Fillet","radius":1,"edges":[[0,10,17]]}},
 {"cmd":"save","path":"plate.cuba"},
 {"cmd":"info"}]
```

Bigger worked examples ship with Cuba: `examples/robot_arm.json` (six-axis robot arm, 6 parts, 79 commands, ~1.5 s), `examples/f450_frame.json` (6-part quadcopter frame, ~2.5 s) and `examples/interceptor_drone.json` (4-part drone, 237 commands, ~20 s).

## 7. Common errors

| Message | Fix |
|---|---|
| `feature N is not an earlier sketch` | the index points at a non-sketch or a later feature |
| `nothing to cut or intersect yet` | the first solid feature must be `Join` |
| `the plane does not cut the part` | `Split` offset outside the part |
| `mesh ... can be viewed, moved, measured and exported but not edited` | the STL is open or has touching parts: repair it, or split it into closed shells |
