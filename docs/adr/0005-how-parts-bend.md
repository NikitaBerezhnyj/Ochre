# A bending part stores a few bone weights per vertex and blends linearly

A part is bound rigidly unless it has weights: then every vertex names up to four bones with shares that add up to 1. `bend_part` computes them along a chain of bones, passing from one bone to the next across the plane that halves each joint, over a blend width (by default half the shorter bone). Only the resulting weights are stored, not the command's width, so mesh operations simply give a new vertex the mix of the ones it came from.

A posed vertex is the weighted sum of the bone matrices (linear blend skinning), because that is what Godot, Unity and graphics cards do with a GLB, so the renders, the window and the engine agree. The price is that the inside of a joint creases and loses volume at sharp bends; dual quaternions and corrective shapes were rejected because the engines would not reproduce them by default. Painting weights by hand is out of scope.
