# Ochre

The words used for a model and its animation, in the code, the MCP tools and the interface.

## Language

**Project**:
Everything about one model: parts, materials, skeleton and clips.
_Avoid_: scene, file

**Part**:
A named piece of the model with its own shape and material.
_Avoid_: object, mesh, node

**Group**:
Parts that carry one label and are selected and moved together. Groups do not nest.
_Avoid_: folder, collection, assembly

**Face**:
A flat polygon of a part.
_Avoid_: polygon, triangle

**Material**:
A named colour and surface finish shared by parts.
_Avoid_: shader, texture

**Paint**:
Colour put on a part over its material, as strokes: a fill of faces or a brush.
_Avoid_: decal, vertex colour

**Skeleton**:
The tree of bones of a project.
_Avoid_: rig, armature

**Bone**:
A named joint that parts are attached to and that turns them.
_Avoid_: joint

**Skin weights**:
How much each bone carries each vertex of a part that bends smoothly.
_Avoid_: vertex groups, influences

**Pose**:
The rotation and offset of bones at one moment.

**Clip**:
A named movement made of keyframes, such as walk or attack.
_Avoid_: animation, action

**Keyframe**:
A pose at a given time in a clip.

**Command**:
One change to a project.
_Avoid_: operation, tool call

**Contact sheet**:
One image showing several frames of a clip side by side.
