# Cuba 1.2

## GitHub release notes

Cuba 1.2 is a big step up from 1.0: more modelling tools, a faster engine, and a window that never waits.

**Modelling**
- Sketch on any plane, not only the main planes and part faces, with construction lines as guides.
- Extrude with a taper, through all, or as a thin wall. Surface loft for thin skins.
- Variable fillet, chamfer with two distances, scale, grid patterns and patterns along a path.
- Holes at any angle. Real modelled threads from the catalogue: metric, UNC, BSP and trapezoidal, inside or out, multi-start.
- Screw bosses with draft and gussets, ribs and domes for plastic parts.
- Fillet all skips smooth edges, and edits keep their fillets and face picks.

**Speed**
- Every finished step is remembered on disk: a design you opened before reopens in about a tenth of a second.
- Edits build in the background, so the window never waits for the model.
- Patterns join in a single pass. A 16-part V16 engine builds from an empty file in about 6.5 s
  (the same script takes about 18 s in SolidCraft 0.59, recorded the same way).
- `cuba play script.json` builds a script in the window at full speed, each part shown as it is finished.

**Files**
- Designs are saved as file format 3. Cuba 1.0 cannot read sketches on other planes and would put them
  back on XY, so open 1.2 designs in 1.2. From now on, a design from a newer Cuba is refused with a
  clear message instead of being built wrong.

**Known issues**
- Importing a STEP file of separate parts that touch can fail when Cuba merges them into one solid
  (also in 1.0). Each part's own STEP imports fine.

**Tested:** 103 models built by 1.2 and 1.0 side by side (none that 1.0 builds right comes out
differently; 31 that failed in 1.0 now build), 86 models built cold, resumed and from the step cache
with identical results, and every model exported to STEP and imported back.

## Microsoft Store: What's new in this version

> Cuba 1.2: sketch on any plane, real modelled threads (metric, UNC, BSP, trapezoidal), tapered,
> through-all and thin extrudes, variable fillets, bosses, ribs, domes, grid and path patterns.
> Designs you opened before reopen in about a tenth of a second, and edits build in the background
> so the window never waits. Designs saved by 1.2 need 1.2 to open.
