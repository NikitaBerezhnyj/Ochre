# Main window

A calm workbench: the model is the largest thing on screen. Modern and rounded, without glow effects or grey-on-grey.

## Tokens
- Ground `#070605`; surfaces `#100e0b`, `#1a1712`, `#2a251d`; text `#f3f0ea`, muted `#aca59a`.
- Accent ochre `#d0902f`, only for selection, active state and the playhead.
- Errors and warnings `#e5604d`.
- Segoe UI Variable 13 px, tabular figures. Cards with 14 px radius and 8 px gaps; buttons and fields 10 to 14 px radius. Targets at least 34 px.

## Layout (1440x900)
The window starts maximized. Icons are Lucide, 18 px, stroke 1.75.

- Top bar: New, Open, Save and the file name on the left; the Model / Animate switch in the middle; Undo, Redo (icons only) and Export on the right.
- Centre: the viewport with orbit, pan, zoom and floor grid. A vertical tool rail on its left edge: Add (opens the six shapes), then Move, Turn, Size / Pull out, Cut / Paint, each an icon over its name. Cut draws the borders of all faces, previews the loop under the pointer in the accent and cuts once per click. Paint drags on a part (one drag, one part, one undo step) and turns the view from beside the model; it draws the brush's rim on the surface and hides outlines and highlights. Animate has no rail.
- Right column: the parts list in its own card (at most a third of the height; in Animate the bone list, which takes the room left over), and below it the properties of the selection (name, transform, surface, colour, bone). Duplicate and Delete are icons beside the Part heading. Transform is Position, Rotation (degrees) and Scale, each with X, Y, Z fields: type a value, or drag the axis letter sideways. One edit or drag is one undo step, and the fields follow gizmo drags and outside changes. Surface has a Smooth toggle (ochre outline when on) and a Subdivide button. A part on a bone also has a Bend smoothly toggle; while it is on, "Bends down to" picks the last bone of the limb and "Curve length" how far around each joint it curves (empty: fitted to the bones).
- Several parts: Shift- or Ctrl-click (view or list) adds or removes one, Ctrl+A takes all, and with Move, Turn or Size a Shift-drag adds every part wholly inside the box, a group only if all of it is inside; Esc drops the box. Move, Turn and Size act on them together about the middle of their bounds, Size only evenly; the panel offers Duplicate, Delete, colour and bone. Pull out, Cut and Paint work on the part chosen last.
- Groups: the list shows a group as one folded row with its count; the chevron shows its parts. With Move, Turn or Size a click in the view takes the whole group and a double-click one part. The panel has a Group choice (None, the groups, New group) and, for a whole group, its name; Ctrl+G makes a group and Ctrl+Shift+G dissolves it.
- Add also offers Model from file, which copies another project in as a group, beside what is there.
- With the Paint tool the right panel is Paint instead: Brush / Fill / Erase / Picture, eight colours and a picker, Size in cm and Softness, and for the part painted last Fill whole part and Remove all paint.
- Picture mode has Add picture, the list of imported pictures and Stick / Repeat. Stick places a sticker with a click; a chosen sticker has an ochre frame with corner handles (drag it to move, a corner to resize), Size and Turn sliders and Remove sticker (Delete). Repeat tiles the picture over the clicked faces, or the whole part, at Repeat size.
- Bottom, Animate only: clip picker, play, loop, timeline with keyframes.
- W, A, S, D held down move the camera over the floor, in Model and Animate; with Ctrl they keep their other meanings.
- Status line with a one-sentence hint about what can be done now.
- Empty project: only the grid; the status line says to press Add.
