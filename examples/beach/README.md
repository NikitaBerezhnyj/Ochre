# Beach platformer set

A white monster and the pieces of one level. `scene.ochre` shows them put together; every other `.ochre` file is one object.

`python examples/beach/build.py` rebuilds everything (needs `target/release/ochre.exe`) and writes `out/beach/<object>/<object>.fbx` with its textures in `Textures/`.

| Object | Use | Size (m), width x height x depth |
| --- | --- | --- |
| monster | player; clips `idle`, `walk`, `jump` | 0.90 x 1.03 x 0.63 |
| sand_block | ground, tiles along X and Z | 2 x 1 x 2 |
| pier | floating platform | 2 x 0.27 x 1.04 |
| water | sea, tiles along X and Z | 2 x 0.2 x 2 |
| crab | hazard | 0.86 x 0.50 x 0.48 |
| corn | pickup | 0.31 x 0.53 x 0.29 |
| cabin | level goal | 1.68 x 2.80 x 1.06 |
| umbrella, deckchair, beach_ball, starfish | props | |

The origin of each object is under its middle, at floor level; models face +Z. `jump` stays in place: the game moves the character.

## Unity

1. Copy the folders from `out/beach` into `Assets`.
2. If a model looks plain, select it, open the Materials tab, press Extract Textures and pick its `Textures` folder.
3. monster, Animation tab: turn on Loop Time for `idle` and `walk`, not for `jump`.

The set was checked in Godot 4.7.2, not in Unity.
