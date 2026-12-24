# Progress notes

Facts for later sessions that the code does not show.

- Planned on 2026-12-23 without an interview: the user asked for no questions and for the whole project to be built by the factory.
- Windows 11, cargo 1.100.1, Node 26, npm 12, Python 3.14, Git.
- `fbxcel` 0.9 (feature `writer`) writes binary FBX at a low level.
- Mesh commands work in the part's own axes and units, `+y` and friends included, so normals reported to an AI should be in the same axes. Face ids are stable, vertex indices are not: extrude, delete and bevel renumber them.
- Bevel accepts convex parts with several faces in one plane (an extruded or inset box). Where such a seam runs into a real corner at a slant, the cut there is slightly tilted; this was accepted.
- Working-copy files can have CRLF endings, so scripted multi-line replacements that expect `\n` silently match nothing.
- Godot 4.7.2 import defaults change clips: the animation optimizer drops the key at a sharp corner and keeps the next one, shifting a peak by up to a frame and bending the ramp before it; tracks that stay at rest are removed. The GLB itself is exact (`GLTFDocument` at run time, with `remove_immutable_tracks` off). Turning `optimizer/enabled` off on the AnimationPlayer in the import settings also keeps every key.
- glTF has no loop flag; Godot's import decides it from the clip name. Clips are exported under their own names, so a looping `walk` arrives not looping, while one named `walk-loop` arrives as `walk`, looping.
- Godot names other nodes before bones, so a node sharing a bone's name renames the bone.
- To check the window from a script: start `npm --prefix app run tauri dev` with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` and drive it over CDP. `window.__TAURI_INTERNALS__.invoke` then page reload changes the project without dialogs. Native file dialogs take `WM_SETTEXT` on the file name edit and `WM_COMMAND` 1 (UI Automation does not expose the field).
- Over CDP, `Input.dispatchMouseEvent` drives the gizmos and face pulling; the native colour picker and select lists do not open that way, so set the value and dispatch `input`/`change`. Reloading a non-empty project frames the camera on its bounds, which moves every screen point.
- The rings of the Turn gizmo (three.js) turn by sideways pointer travel, not by going round the ring, so a scripted drag along the ring barely turns anything.
- Stopping the `tauri dev` task can leave `ochre-app.exe` running with the debugging port open; end it by process id.
- A running window writes `%LOCALAPPDATA%\Ochre\link-<port>.json`, and `ochre` then changes its open file in memory, not on disk. A test or script that means the file must not have it open in a window; setting `LOCALAPPDATA` on the `ochre` process hides running windows from it.
