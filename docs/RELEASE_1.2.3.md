Cuba 1.2.3 fixes the problems found by designing real parts by hand, from sketch to assembly.

**Your work is safer**
- Closing Cuba, New or Open with an unfinished sketch now asks to save first. Before, the sketch was lost without a word. The title shows ● for an open sketch too.
- Ctrl+S in the middle of a sketch saves it and leaves the sketch open.
- New really starts clean: an open sketch no longer stays on screen.
- Importing a STEP, IGES, STL or 3MF file that changed since last time now shows the new shape. Before, Cuba could show the old one.
- Undo stops at the design you opened. Before, it could go one step further to an empty design that still carried the file's name, and Ctrl+S would have emptied the file.

**Numbers**
- Double-clicking a number selects all of it, so what you type replaces it. Before, typing 62.5 over 80.0 that way gave 62.
- Double-clicking a number box, such as the plane offset, no longer presses the button next to it.

**Assemblies**
- Copying a part works. Before, it closed Cuba.
- Interference no longer misses an overlap it cannot work out exactly: it is measured from the meshes instead and shown as "about". Before, such a pair was reported as clear.
- It shows that it is checking while it works.
- Long part names no longer run under the buttons.

**Sketching**
- The first Esc stops the drawing tool and a second Esc finishes the sketch.
- Facing a sketch plane is true to scale, so straight lines look straight and clicks land where they should. The view goes back to perspective afterwards.
- Lines drawn almost level or upright become level or upright.
- A new dimension takes the number you type next. Double-click a dimension on the sketch to change it.
- Round corner stays round: tangent to both sides, with its radius held.
- Trim keeps the constraints on sides that are still there.
- Dimension and constraint labels sit in the middle of their line and stay readable over a light part.
- On the Front and Right planes the pointer shows real X, Y and Z, so up counts up.
- Edit sketch turns the view to face the sketch.

**Modelling**
- Sweep follows the line or spline you drew, without picking it from a list, and builds faster.
- Move starts at zero instead of turning the part by 45°.
- Push/pull, draft and delete face ask for a face instead of adding a step that fails.
- A draft that cuts through a wall says so in plain words.
- A surface loft that cannot be made says why in plain words.
- A new part starts with the origin in the middle of the view.
- Searching "thread" finds Hole.

Designs from 1.2.2 open unchanged.

**Download:** `Cuba-Setup-x64.exe` (28 MB, per-user, no admin rights), or get Cuba CAD from the Microsoft Store. Copies installed with the 1.2.1 or 1.2.2 installer update themselves.
