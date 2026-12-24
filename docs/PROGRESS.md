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
- `npm --prefix app run bundle` builds the installer. The `ochre.exe` sidecar is configured in `tauri.release.conf.json` only, because `tauri-build` would otherwise fail every `cargo build` while the sidecar file is missing.
- The installer's folder is `%LOCALAPPDATA%\Ochre`, the same one the link discovery files go into.
- Memory of the release app on 2026-12-24 (private working set, character of 17 parts, window visible, WebView2 debugging port on except for the empty window): empty 109 MB, character open 113 MB, walk playing 228 MB after 1 min and 256 MB after 5 min (renderer 126 to 133 MB, WebView2 browser process 31 to 44 MB); `ochre.exe mcp` 2 MB. Accepted as it is. Longer playback was not measured.
- This machine has no `Win32_PerfRawData_PerfProc_Process` WMI class; read the private working set with `K32GetProcessMemoryInfo` (`PROCESS_MEMORY_COUNTERS_EX2`).
- To run a second window next to the user's (their `tauri dev`), give it its own `WEBVIEW2_USER_DATA_FOLDER`, or it joins the running WebView2 processes and ignores the debugging port.
- Godot's editor import compresses meshes (positions are quantised, and normals bend badly when the GLB has no tangents or UVs); loading with `GLTFDocument` does not, so check vertex data on both.
- Paint bakes anew on each call. The window caches each part's texture in `Document` and fetches the pixels apart from the part data; `ochre-core` is built with optimisation in dev builds because a brush drag bakes on every step.
- Pictures, like all paint, live in part space, so a stretched part (non-uniform scale) stretches its stickers and tiles.
- A painted change shows with a delay in a dev build (measured: preview about 180 ms, fetching the texture about 530 ms, brush and sticker alike); over CDP wait before reading the DOM or taking a screenshot.
- FBX was checked in Unity 6000.6.0f1 batch mode on 2026-12-24 (the licence warning there is harmless): the sample and example models import with the right triangle counts, size, facing, bone names, clip names and lengths, posed bone positions (within 0.3 mm; the default keyframe reduction moves the example's walk by up to 5 mm) and material colours. Painted textures are assigned only after Extract Textures into the model's folder or `Textures/` beside it. The Godot tests cannot see any of this, so repeat the Unity check after changing `fbx.rs`: put the files in `<scratch>/Assets`, add an `Assets/Editor` script and run `Unity.exe -batchmode -nographics -quit -projectPath <scratch> -executeMethod Class.Method -logFile <log>`.
- Autodesk's FBX reader (Unity) is stricter than Godot's: it wants the matching FileId, CreationTime and footer id, and drops an AnimationLayer with nothing inside.
- Unity poses the imported FBX prefab in the first frame of a clip (the example: `walk`), so renderer bounds there are not the model's size; `sharedMesh.bounds`, or importing with `importAnimation` off, gives the exact rest pose. Setting `ActiveAnimStackName`, `Takes`/`Current` or putting an empty AnimationStack first did not change it (tried 2026-12-24).
