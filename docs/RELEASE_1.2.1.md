Cuba 1.2.1 fixes how assemblies, holes, patterns, sketches and file exchange behave, and smooths many small parts of the window.

**Assemblies**
- A mate remembers the face direction it was made on. If that face goes away, Cuba says so instead of moving the part onto another face.
- STEP export writes each part under its own name inside an assembly named after the file.
- Importing a STEP file with several solids makes one part per solid.
- The interference result clears as soon as a part, a mate or the model changes.

**Modelling**
- A hole clicked on any face drills into the part, with a button to flip it. Its depth fits the part, and counterbore and countersink heads follow the bolt size.
- Circular patterns turn about any point, and Mirror takes a plane offset.
- Revolve picks the sketch axis the profile sits on.
- A sweep can take its path from a line or spline in another sketch.

**Sketching**
- Shapes start where the mouse was pressed, and click-click works as well as dragging.
- Dragged points snap to other points, the origin and the axes.
- The origin and axes can be selected and dimensioned to.
- Equal radius works on any number of circles.
- Ctrl+Z inside a sketch undoes the last sketch step.

**Window**
- Typing a number is one undo step. Measure snaps to corners and edges.
- Drawings show the outlines of round faces.
- The zoom stays steady when you change tools, and the ribbon keeps its height.
- The title shows unsaved changes. Save and export suggest the design's name.
- Enter applies Fillet, Chamfer, Shell and the other face tools. S starts a slot.
- Ctrl+K finds Sweep, Loft, Coil, Sheet metal, Shell, Draft, Split, patterns, Mirror, Section, Import and Interference.
- Plain error messages for sweeps, threads and steps that cannot be built.

Designs from 1.2 open unchanged. Same size and speed as 1.2.

**Download:** `Cuba-Setup-x64.exe` (28 MB, per-user, no admin rights), or get Cuba CAD from the Microsoft Store.
