# Paint is strokes in part space, baked into a texture when needed

A part keeps its paint as an ordered list of strokes: fills naming face ids (or the whole part) and round brushes through points in the part's own axes. A brush without a colour erases, showing whatever the material's colour is at the time. No image is stored. `ochre-core` bakes one texture per painted part whenever a renderer or exporter asks, with its own UVs: every face is laid flat into a piece of the image of its own, so there is no UV editor and nothing to unwrap again after a mesh edit. A stored bitmap with stored UVs was rejected because every mesh operation would have to carry both across, and undo snapshots and the `.ochre` file would grow with them.

What this means for mesh edits:

- Fills follow faces. A face cut into several by subdivide, loop cut or inset passes its fills to the new ones; the walls of an extrusion and the strips of a bevel are new surface and get only fills of the whole part.
- Brush paint stays at its place in part space. It moves with the part but not with vertices moved away from it.
- The brush paints everything within its radius in space, so it goes round edges, and through walls thinner than the radius.

A painted part is exported with a material of its own, named after the material and the part, whose texture already holds the material's colour.
