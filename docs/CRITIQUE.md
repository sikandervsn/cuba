# Cuba, reviewed by a Fusion 360 / SolidWorks user

Written from the chair of someone who has spent years in SolidWorks and Fusion: what breaks flow, what makes me close the app, and what I would need before I trusted it with real parts. Blunt on purpose. ✅ = fixed in 1.1, the rest is the roadmap.

## Dealbreakers (I would close the app)

1. **I can't sketch on a face.** Every SolidWorks part starts with "click the top face, sketch". In Cuba I have to pick Top/Front/Right and type an offset that I first have to measure. ✅ *1.1: "On face" in the Sketch ribbon: click any flat face and the sketch plane jumps there (faces parallel to the main planes; angled faces are next).*
2. **Fillets and holes are tied to coordinates, not to geometry.** Change the plate thickness and the fillet on the top edge silently misses. This is the "topological naming problem", and it is the #1 reason people quit parametric tools. *Roadmap P0: persistent face/edge names.*
3. **No crash recovery.** One crash and an hour of work is gone. Fusion autosaves to the cloud and SolidWorks has auto-recover. ✅ *1.1: autosave every 60 s to `%LOCALAPPDATA%\Cuba\autosave.cuba`; on the next start Cuba offers to restore it.*
4. **I can't change the order of features.** In SolidWorks I drag a feature up the tree, and in Fusion I drag it on the timeline. ✅ *1.1: ▲/▼ on every step in the browser and `reorder{index,to}` for agents; Cuba refuses a move that would put a feature before the sketch it uses.*

## Daily friction (slows me down every minute)

5. **Zoom goes to the centre of the screen, not to the mouse.** Every pro tool zooms where you point. ✅ *1.1: zoom to cursor.*
6. **Number fields don't accept math.** I type `25.4*2`, `120/3`, `(40-6)/2` all day. ✅ *1.1: every number field evaluates + − × ÷, brackets, `^`, `pi`, `sqrt()`; `in` and `mm` units too (`1.5in` → 38.1).*
7. **No mass properties.** Mass alone isn't enough. I need the centre of gravity and surface area (for coating and cost) before I send a part out. ✅ *1.1: Inspect › Mass properties shows volume, area, mass and centre of mass; `info` returns them too, along with how many separate bodies the part has.*
8. **No named parameters or design table.** I can't drive `wall = 3` from one place. *Roadmap P0.*
9. **No view cube, no orthographic toggle, no saved views.** *Roadmap.*
10. **Sketch dimensions live in a side panel, not on the canvas,** and there's no drag-to-solve with live dimension readouts. *Roadmap P0.*
11. **No construction lines, project/convert edges, offset entities or sketch text.** *Roadmap P0.*
12. **No reference geometry**: planes at an angle, mid-planes, axes. *Roadmap P0.*
13. **No inch documents.** Half of my suppliers send imperial drawings. Typing `in` in fields (1.1) helps, but full unit settings are needed.

## Trust and output (would a shop accept my files?)

14. **Drawings are automatic only.** I can't add section/detail views, tolerances, GD&T, a BOM table or my own title block, and PDF/DXF export is missing. A machinist cannot quote from the current SVG alone.
15. **Assemblies only have planar and concentric mates.** No distance, angle, gear, slot or limit mates, no sub-assemblies, no exploded views and no BOM.
16. **No standard parts library** (screws, bearings, extrusions). I model an M3 screw by hand in 2025?
17. **Sheet metal is a single bent strip.** No flanges, hems, reliefs or flat-pattern DXF.
18. **Imported STLs stay dumb meshes.** Good for viewing, but there's no mesh-to-B-rep conversion yet.

## What Cuba already does better than both

- It **starts instantly** and installs in 26 MB, with no account and no internet.
- **Everything is a replayable JSON command**, so an AI agent can build a 237-step drone in 17 s and I can keep editing every step by hand. Neither SolidWorks nor Fusion can do that.
- The **feature history is plain text**, so it diffs and versions in git.

## What shipped in 1.1 from this list

Sketch on face · crash recovery · feature reordering · zoom to cursor · math and units in number fields · mass properties (centre of mass, area, body count).

Simulation was taken out of Cuba. It will come back as a dedicated product, **Cuba Sim** (real 3D and 2D physics), listed as upcoming on the website.
