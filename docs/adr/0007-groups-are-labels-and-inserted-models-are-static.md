# Groups are labels on parts, and an inserted model arrives without its skeleton

A group is a name that parts carry. It has no transform of its own and does not nest, so nothing about mesh evaluation, posing or export changes: moving a group moves each of its parts.

`insert_project` copies another project's parts, materials, pictures and paint as one group. It leaves the skeleton and clips behind. Bones are in model space and do not move with a part, so a copied skeleton would stop fitting the first time the group is moved, and two skeletons would have to be merged into one.

A project with groups cannot be opened by versions from before them, which reject fields they do not know.
