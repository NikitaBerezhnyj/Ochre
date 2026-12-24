<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { ask as confirm, open, save } from "@tauri-apps/plugin-dialog";
  import { onMount, untrack } from "svelte";
  import ArrowUpFromLine from "@lucide/svelte/icons/arrow-up-from-line";
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Download from "@lucide/svelte/icons/download";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Move from "@lucide/svelte/icons/move";
  import Paintbrush from "@lucide/svelte/icons/paintbrush";
  import Plus from "@lucide/svelte/icons/plus";
  import Redo2 from "@lucide/svelte/icons/redo-2";
  import Rotate3d from "@lucide/svelte/icons/rotate-3d";
  import Save from "@lucide/svelte/icons/save";
  import Scaling from "@lucide/svelte/icons/scaling";
  import Scissors from "@lucide/svelte/icons/scissors";
  import Shapes from "@lucide/svelte/icons/shapes";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import AddShapes from "../lib/AddShapes.svelte";
  import SelectionPanel from "../lib/SelectionPanel.svelte";
  import { clamp, keyAt, keyCommand, latest, newClip, sameTime, snap, STEP, turnCommands } from "../lib/animation";
  import Bones from "../lib/Bones.svelte";
  import type { Brush } from "../lib/brush";
  import type { Command, Document, Loop, Part, Pose, Posed, Vector } from "../lib/document";
  import Inspector from "../lib/Inspector.svelte";
  import { loadPaint } from "../lib/paint";
  import PaintPanel from "../lib/PaintPanel.svelte";
  import { addShape, duplicateParts, freeName, groupsOf, type shapes } from "../lib/parts";
  import { sizeSticker, type Chosen } from "../lib/sticker";
  import Timeline from "../lib/Timeline.svelte";
  import { createViewport, type Tool } from "../lib/viewport";

  let current = $state.raw<Document>({
    path: null,
    unsaved: false,
    canUndo: false,
    canRedo: false,
    parts: [],
    materials: [],
    bones: [],
    clips: [],
    pictures: [],
  });
  let animating = $state(false);
  let clipName = $state<string | null>(null);
  /** Seconds into the clip. */
  let time = $state(0);
  let playing = $state(false);
  let boneName = $state<string | null>(null);
  let posed = $state.raw<Posed>({ pose: {}, matrices: [] });
  /** The pose without any drag in progress. */
  let settled: Pose = {};
  let timeline = $state<ReturnType<typeof Timeline>>();
  let timelineDragging = $state(false);
  let inspector = $state<ReturnType<typeof Inspector>>();
  let inspectorDragging = $state(false);
  /** The parts as the drag in progress would leave them. */
  let previewed = $state.raw<Part[] | null>(null);
  /** Chosen parts; the one chosen last is `selected`. */
  let picked = $state.raw<string[]>([]);
  const selected = $derived(picked.at(-1) ?? null);
  let tool = $state<Tool>("move");
  /** Chosen faces of the selected part, for pulling out. */
  let faces = $state.raw<number[]>([]);
  let brush = $state.raw<Brush>({
    mode: "brush",
    color: [0.0667, 0.0667, 0.0667],
    radius: 0.025,
    softness: 0.2,
    picture: null,
    repeat: false,
    width: 0.2,
    tile: 0.2,
  });
  /** The sticker taken hold of last. */
  let chosen = $state.raw<Chosen | null>(null);
  let notice = $state<{ text: string; failed: boolean } | null>(null);
  let busy = false;
  let stage: HTMLElement;
  let shapeMenu = $state<HTMLElement>();
  let viewport = $state.raw<ReturnType<typeof createViewport>>();

  const part = $derived(current.parts.find((p) => p.name === selected));
  const chosenParts = $derived(picked.flatMap((name) => current.parts.find((p) => p.name === name) ?? []));
  const groups = $derived(groupsOf(current.parts));
  /** The list: parts on their own, and each group where its first part is. */
  const rows = $derived(
    current.parts.flatMap((p): ({ part: Part } | { part: null; group: string; members: Part[] })[] => {
      if (!p.group) return [{ part: p }];
      const members = current.parts.filter((m) => m.group === p.group);
      return members[0] === p ? [{ part: null, group: p.group, members }] : [];
    }),
  );
  /** Groups whose parts the list shows. */
  let unfolded = $state.raw<string[]>([]);
  const marked = $derived(tool === "paint" && brush.mode === "picture" && !brush.repeat ? chosen : null);
  const stickerPart = $derived(current.parts.find((p) => p.name === marked?.part));
  const sticker = $derived(stickerPart?.stickers.find((s) => s.name === marked?.sticker));
  const clip = $derived(current.clips.find((c) => c.name === clipName) ?? current.clips[0]);
  const bone = $derived(current.bones.find((b) => b.name === boneName));
  const rotation = $derived<Vector>((bone && posed.pose[bone.name]?.rotation) || [0, 0, 0]);
  const attached = $derived(current.parts.filter((p) => (p.bends.length ? p.bends.includes(bone?.name ?? "") : p.bone === bone?.name)).map((p) => p.name));
  const height = $derived.by(() => {
    let top = 0;
    for (const p of current.parts) for (let i = 1; i < p.positions.length; i += 3) top = Math.max(top, p.positions[i]);
    return +(top || 1.6).toFixed(3);
  });
  const drawable = $derived(current.parts.some((p) => p.positions.length > 0));
  const title = $derived(current.path ? fileName(current.path) : "Untitled");
  const tools: { tool: Tool; label: string; tip: string; hint: string; icon: typeof Move; group?: boolean }[] = [
    { tool: "move", label: "Move", icon: Move, group: true, tip: "Move the selected part (1)", hint: "Drag an arrow to move it." },
    { tool: "turn", label: "Turn", icon: Rotate3d, tip: "Turn the selected part (2)", hint: "Drag a ring to turn it." },
    { tool: "size", label: "Size", icon: Scaling, tip: "Stretch or shrink the selected part (3)", hint: "Drag a handle to resize it; the middle one keeps its proportions." },
    { tool: "pull", label: "Pull out", icon: ArrowUpFromLine, group: true, tip: "Pull faces out, or push them in (extrude) (4)", hint: "" },
    { tool: "cut", label: "Cut", icon: Scissors, tip: "Add a ring of edges around a part (loop cut) (5)", hint: "" },
    { tool: "paint", label: "Paint", icon: Paintbrush, group: true, tip: "Paint on the parts (6)", hint: "" },
  ];
  const posingHint = $derived(
    !current.bones.length
      ? "Add a skeleton on the right."
      : !clip
        ? "Press New clip below, then turn the bones."
        : playing
          ? "Playing. Press Pause to change the pose."
          : bone
            ? `“${bone.name}” is selected. Drag a ring to turn it; a keyframe is kept at the playhead.`
            : "Click a joint or a part to choose a bone. Drag the timeline to pick a moment.",
  );
  const pictureHint = $derived(
    !brush.picture
      ? "Press Add picture on the right and choose a PNG or JPEG file."
      : brush.repeat
        ? "Click a face to cover it with the picture. Drag beside the model to turn the view."
        : sticker
          ? "Drag the sticker to move it, or a corner to resize it. Delete removes it."
          : "Click a part to stick the picture there. Drag a sticker to move it.",
  );
  const hint = $derived(
    animating
      ? posingHint
      : !current.parts.length
      ? "Press Add to make a shape, or open a project with Ctrl+O."
      : tool === "paint" && brush.mode === "picture"
        ? pictureHint
        : tool === "paint"
        ? `${brush.mode === "fill" ? "Click a face to colour it" : brush.mode === "erase" ? "Drag on a part to rub its paint off" : "Drag on a part to paint it"}. Drag beside the model to turn the view.`
        : tool === "cut"
        ? "Point near an edge to see the ring that crosses it, then click to cut there."
        : tool === "pull"
        ? faces.length
          ? "Drag a highlighted face to pull it out or push it in. Shift-click adds more faces."
          : "Click a face of a part to choose it."
        : chosenParts.length > 1
          ? `${chosenParts.length} parts are selected. ${tools.find((t) => t.tool === tool)!.hint}${chosenParts.some((p) => p.group) ? " Double-click picks one part of a group." : ""}`
          : part
            ? `“${part.name}” is selected. ${tools.find((t) => t.tool === tool)!.hint} Shift-click or Shift-drag selects more.`
            : "Click a part to select it, Shift-drag to select with a box. Drag to turn the view, WASD or right-drag to move it.",
  );

  const projects = [{ name: "Ochre project", extensions: ["ochre"] }];

  $effect(() => viewport?.show(current.parts));
  $effect(() => viewport?.select(chosenParts, tool === "pull" ? faces : [], tool));
  $effect(() => viewport?.mark(marked));
  // A part or bone picked in the view may be scrolled out of its list.
  $effect(() => {
    void [selected, boneName, animating];
    (document.querySelector(".side nav [data-primary]") ?? document.querySelector('.side nav [aria-pressed="true"]'))?.scrollIntoView({ block: "nearest" });
  });
  $effect(() =>
    viewport?.setRig(
      animating
        ? { bones: current.bones, matrices: posed.matrices, selected: boneName, rotation, posable: !!clip && !playing }
        : null,
    ),
  );
  // Whatever the pose depends on has changed.
  $effect(() => {
    void [animating, current, clip?.name, time];
    untrack(refresh);
  });
  $effect(() => {
    if (!playing) return;
    const { length, loop } = untrack(() => clip!);
    const from = untrack(() => time);
    const start = performance.now() - (from < length ? from : 0) * 1000;
    let frame = requestAnimationFrame(function tick(now) {
      const seconds = Math.max(now - start, 0) / 1000;
      if (!loop && seconds >= length) {
        time = length;
        playing = false;
        return;
      }
      time = seconds % length;
      frame = requestAnimationFrame(tick);
    });
    return () => cancelAnimationFrame(frame);
  });

  onMount(() => {
    const created = createViewport(stage, {
      pick: choose,
      boxed,
      brush: () => brush,
      painted: (name) => choose(name),
      chose: (next) => (chosen = next),
      pullAxis,
      loopAt,
      cut,
      preview,
      commit,
      pickBone: (name, hit) => {
        boneName = name;
        notice =
          !name && hit ? { text: `“${hit}” is not attached to a bone. Attach it in Model.`, failed: false } : null;
      },
      turn: (rotation) => turnCommands(clip!, time, current.bones, settled, { bone: boneName!, rotation }),
    });
    viewport = created;
    run(async () => load(await ask("view")));
    const listening = listen("changed", changedOutside);
    const closing = getCurrentWindow().onCloseRequested(async (event) => {
      if (!(await mayDiscard())) event.preventDefault();
    });
    return () => {
      listening.then((stop) => stop());
      closing.then((stop) => stop());
      created.dispose();
    };
  });

  /** Runs a command that answers with the project, and fetches the paint it names. */
  async function ask(command: string, args?: Record<string, unknown>) {
    const next = await invoke<Document>(command, args);
    await loadPaint(next.parts);
    return next;
  }

  function fileName(path: string) {
    return path.split(/[\\/]/).pop()!;
  }

  /** Whether the tool in hand can work on several parts at once. */
  const many = (tool: Tool) => tool === "move" || tool === "turn" || tool === "size";

  /** A part of a group stands for the whole of it, unless meant `alone` or the tool takes one part. */
  function choose(name: string | null, face: number | null = null, add = false, alone = false) {
    if (tool !== "pull" || face === null) faces = [];
    else if (name !== selected || !add) faces = [face];
    else faces = faces.includes(face) ? faces.filter((f) => f !== face) : [...faces, face];
    const group = current.parts.find((p) => p.name === name)?.group;
    // The one pointed at comes last, so that it is the part the panel and other tools take.
    const names =
      group && !alone && many(tool)
        ? [...current.parts.filter((p) => p.group === group && p.name !== name).map((p) => p.name), name!]
        : name
          ? [name]
          : [];
    if (add && many(tool)) {
      const others = picked.filter((p) => !names.includes(p));
      if (name) picked = others.length === picked.length - names.length ? others : [...others, ...names];
    } else picked = names;
    if (group && names.length === 1) unfolded = [...new Set([...unfolded, group])];
    if (chosen?.part !== name) chosen = null;
    notice = null;
  }

  function pickTool(next: Tool) {
    tool = next;
    if (next !== "pull") faces = [];
    if (!many(next)) picked = picked.slice(-1);
  }

  /** Adds what a box holds; a group only if the box holds all of it. */
  function boxed(inside: string[]) {
    const cut = new Set(current.parts.filter((p) => !inside.includes(p.name)).flatMap((p) => p.group ?? []));
    const names = inside.filter((name) => !cut.has(current.parts.find((p) => p.name === name)?.group ?? ""));
    picked = [...picked.filter((p) => !names.includes(p)), ...names];
  }

  async function pullAxis(part: string, faces: number[], face: number) {
    try {
      return await invoke<Vector>("pull_axis", { part, faces, face });
    } catch (error) {
      notice = { text: String(error), failed: true };
      return null;
    }
  }

  const loopAt = (part: string, face: number, point: Vector) => invoke<Loop>("loop_at", { part, face, point });

  async function cut(name: string, face: number, point: Vector) {
    try {
      const { edge } = await loopAt(name, face, point);
      await change([{ type: "loop_cut", name, edge }], () => choose(name));
    } catch (error) {
      notice = { text: String(error), failed: true };
    }
  }

  function update(next: Document) {
    previewed = null;
    current = next;
    picked = picked.filter((name) => next.parts.some((p) => p.name === name));
    const kept = next.parts.find((p) => p.name === picked.at(-1));
    faces = faces.filter((face) => kept?.faces.includes(face));
    const holder = next.parts.find((p) => p.name === chosen?.part);
    if (!holder?.stickers.some((s) => s.name === chosen?.sticker)) chosen = null;
    if (!next.pictures.includes(brush.picture!)) brush = { ...brush, picture: next.pictures.at(-1) ?? null };
    if (!next.bones.some((b) => b.name === boneName)) boneName = null;
    const shown = next.clips.find((c) => c.name === clipName) ?? next.clips[0];
    clipName = shown?.name ?? null;
    if (!shown) time = 0;
    else if (time > latest(shown) && !keyAt(shown, time)) time = latest(shown);
  }

  /** Shows what the CLI or MCP changed, but not under a drag, which relies on what it started on. */
  async function changedOutside() {
    if (viewport?.dragging() || timelineDragging || inspectorDragging) return void setTimeout(changedOutside, 100);
    pause();
    update(await ask("view"));
  }

  /** For a different project, which is looked at afresh. */
  function load(next: Document) {
    picked = [];
    faces = [];
    boneName = null;
    clipName = null;
    time = 0;
    playing = false;
    settled = {};
    posed = { pose: {}, matrices: [] };
    update(next);
    viewport?.show(next.parts);
    viewport?.frame();
  }

  /** One action at a time, so that a held hotkey cannot stack dialogs. */
  async function run(action: () => Promise<string | void>) {
    if (busy) return;
    busy = true;
    notice = null;
    try {
      const done = await action();
      if (done) notice = { text: done, failed: false };
    } catch (error) {
      notice = { text: String(error), failed: true };
    } finally {
      busy = false;
    }
  }

  /** Whether the project on screen may be replaced or closed. */
  async function mayDiscard() {
    if (!current.unsaved) return true;
    return confirm(`“${title}” has changes that are not saved. Discard them?`, {
      title: "Ochre",
      kind: "warning",
      okLabel: "Discard",
      cancelLabel: "Keep editing",
    });
  }

  const newProject = () =>
    run(async () => {
      if (await mayDiscard()) load(await ask("new_project"));
    });

  const openProject = () =>
    run(async () => {
      if (!(await mayDiscard())) return;
      const path = await open({ filters: projects });
      if (path) load(await ask("open", { path }));
    });

  const saveProject = (choosePath = false) =>
    run(async () => {
      let path: string | null = null;
      if (choosePath || !current.path) {
        path = await save({ filters: projects, defaultPath: current.path ?? "model.ochre" });
        if (!path) return;
        // Not every system's dialog adds the extension.
        if (!/\.ochre$/i.test(path)) path += ".ochre";
      }
      update(await ask("save", { path }));
      return `Saved ${fileName(current.path!)}`;
    });

  const exportModel = () =>
    run(async () => {
      if (!drawable) return;
      let path = await save({
        filters: [
          { name: "GLB model", extensions: ["glb"] },
          { name: "FBX model, for Unity", extensions: ["fbx"] },
        ],
        defaultPath: (current.path ?? "model.ochre").replace(/\.ochre$/i, "") + ".glb",
      });
      if (!path) return;
      if (!/\.(glb|fbx)$/i.test(path)) path += ".glb";
      await invoke("export", { path });
      return `Exported ${fileName(path)}`;
    });

  const addPicture = () =>
    run(async () => {
      const path = await open({ filters: [{ name: "Picture", extensions: ["png", "jpg", "jpeg"] }] });
      if (!path) return;
      const wanted = fileName(path).replace(/\.[^.]*$/, "");
      const name = freeName(wanted, current.pictures.map((name) => ({ name })));
      update(await ask("apply", { commands: [{ type: "add_picture", name, file: path }] }));
      brush = { ...brush, picture: name };
      chosen = null;
      return `Added “${name}”`;
    });

  const step = (command: "undo" | "redo") =>
    run(async () => {
      pause();
      update(await ask(command));
    });

  /** Applies the commands as one undo step. `then` runs before the new project is looked at. */
  async function change(commands: Command[], then?: () => void) {
    pause();
    previewEnded();
    notice = null;
    try {
      const next = await ask("apply", { commands });
      then?.();
      update(next);
    } catch (error) {
      discard();
      notice = { text: String(error), failed: true };
    }
  }

  /** Ends a drag; null means that nothing changed. */
  function commit(commands: Command[] | null) {
    if (commands) return void change(commands);
    previewEnded();
    discard();
  }

  /** Forgets what a preview showed. */
  function discard() {
    previewed = null;
    viewport?.restore(current.parts);
    refresh();
  }

  /** The commands of the drag in progress. */
  let draft: Command[] | null = null;
  let stale = false;
  let asking = false;
  let generation = 0;

  /** Asks for what should be on screen. Only the latest is worth asking for. */
  async function refresh() {
    stale = true;
    if (asking) return;
    asking = true;
    while (stale) {
      stale = false;
      const asked = generation;
      const commands = draft;
      try {
        if (animating) {
          const next = await invoke<Posed>("pose", { commands: commands ?? [], clip: clip?.name ?? null, time });
          if (asked !== generation) continue;
          posed = next;
          if (!commands) settled = next.pose;
        } else if (commands) {
          const parts = await invoke<Part[]>("preview", { commands });
          await loadPaint(parts);
          if (asked !== generation) continue;
          previewed = parts;
          viewport?.show(parts);
          viewport?.follow(parts.find((p) => p.name === selected));
        }
        if (commands) notice = null;
      } catch (error) {
        if (asked === generation) notice = { text: String(error), failed: true };
      }
    }
    asking = false;
  }

  /** Shows what the commands would do. */
  function preview(commands: Command[]) {
    pause();
    draft = commands;
    refresh();
  }

  /** A preview that answers after this is out of date. */
  function previewEnded() {
    generation++;
    draft = null;
  }

  function setMode(next: boolean) {
    pause();
    animating = next;
    notice = null;
  }

  function seek(to: number) {
    playing = false;
    time = to;
  }

  function pause() {
    if (!playing) return;
    playing = false;
    time = clamp(time, clip!);
  }

  function togglePlay() {
    if (playing) pause();
    else if (clip) playing = true;
  }

  function chooseClip(name: string) {
    playing = false;
    clipName = name;
    const next = current.clips.find((c) => c.name === name);
    if (next) time = clamp(time, next);
  }

  function createClip() {
    const name = freeName("Clip 1", current.clips);
    change(newClip(name, current.bones), () => {
      clipName = name;
      time = 0;
    });
  }

  function addKey() {
    if (clip && !playing && !keyAt(clip, time)) change([keyCommand(clip, time, current.bones, settled)]);
  }

  function removeKey() {
    const key = clip && !playing ? keyAt(clip, time) : undefined;
    if (key) change([{ type: "delete_keyframe", clip: clip.name, time: key.time }]);
  }

  function straighten() {
    if (!clip || !bone) return;
    const turned = { bone: bone.name, rotation: [0, 0, 0] as Vector };
    change(turnCommands(clip, time, current.bones, settled, turned));
  }

  function renamed(from: string, to: string) {
    picked = picked.map((name) => (name === from ? to : name));
  }

  function removeSticker() {
    if (marked) change([{ type: "delete_sticker", name: marked.part, sticker: marked.sticker }]);
  }

  function add(shape: (typeof shapes)[number]) {
    shapeMenu?.hidePopover();
    const made = addShape(current, shape, part);
    change(made.commands, () => choose(made.name));
  }

  function duplicate() {
    if (!chosenParts.length) return;
    const made = duplicateParts(current, chosenParts);
    change(made.commands, () => (picked = made.names));
  }

  function remove() {
    if (chosenParts.length) change(chosenParts.map((p) => ({ type: "delete_part", name: p.name })));
  }

  /** Puts the chosen parts into a group, a new one if not named; null takes them out. */
  function regroup(group: string | null = freeName("Group", groups.map((name) => ({ name })))) {
    const commands = chosenParts
      .filter((p) => p.group !== group)
      .map((p) => ({ type: "set_part_group", name: p.name, group }));
    if (commands.length) change(commands);
  }

  /** Picks a group by its heading in the list. */
  function chooseGroup(members: Part[], add: boolean) {
    if (!many(tool)) pickTool("move");
    choose(members.at(-1)!.name, null, add);
  }

  const toggle = (group: string) =>
    (unfolded = unfolded.includes(group) ? unfolded.filter((g) => g !== group) : [...unfolded, group]);

  const insertModel = () =>
    run(async () => {
      shapeMenu?.hidePopover();
      const path = await open({ filters: projects });
      if (!path) return;
      pause();
      const wanted = fileName(path).replace(/\.[^.]*$/, "");
      const name = freeName(wanted, groups.map((name) => ({ name })));
      const command = { type: "insert_project", name, file: path };
      // A look at it first, to put it beside what is already there.
      const shown = await invoke<Part[]>("preview", { commands: [command] });
      const x = (parts: Part[]) => parts.flatMap((p) => p.positions.filter((_, i) => i % 3 === 0));
      const [mine, others] = [shown.filter((p) => p.group === name), x(current.parts)];
      const beside = others.length
        ? others.reduce((a, b) => Math.max(a, b)) - x(mine).reduce((a, b) => Math.min(a, b)) + 0.1
        : 0;
      update(await ask("apply", { commands: [{ ...command, position: [+beside.toFixed(3), 0, 0] }] }));
      if (!many(tool)) pickTool("move");
      picked = mine.map((p) => p.name);
      viewport?.show(current.parts);
      viewport?.frame();
      return `Added “${name}” as a group. Its skeleton and clips stay in its own file.`;
    });

  function selectAll() {
    if (animating) return;
    if (!many(tool)) pickTool("move");
    picked = current.parts.map((p) => p.name);
  }

  function groupKey(out: boolean) {
    if (!animating) regroup(out ? null : undefined);
  }

  function hotkey(event: KeyboardEvent) {
    // Nothing else may change the project under a drag.
    if (viewport?.dragging() || timelineDragging || inspectorDragging) {
      event.preventDefault();
      if (event.code !== "Escape") return;
      if (timelineDragging) timeline?.cancel();
      else if (inspectorDragging) inspector?.cancel();
      else viewport?.cancel();
      return;
    }
    // A text field keeps its own Delete, Esc and undo.
    const typing =
      event.target instanceof HTMLInputElement && !["color", "checkbox", "range"].includes(event.target.type);
    if (typing && !["KeyS", "KeyO", "KeyN"].includes(event.code)) return;
    if (animating && !event.ctrlKey && !(event.target instanceof HTMLSelectElement)) {
      const to = (seconds: number) => clip && seek(clamp(seconds, clip));
      const action = {
        Space: togglePlay,
        KeyK: addKey,
        Delete: removeKey,
        Escape: () => (boneName = null),
        ArrowLeft: () => to(snap(time) - STEP),
        ArrowRight: () => to(sameTime(time, snap(time)) ? time + STEP : snap(time)),
      }[event.code];
      if (action) {
        // Space would also press the button that has the focus.
        event.preventDefault();
        action();
      }
      return;
    }
    if (animating && event.code === "KeyD") return void event.preventDefault();
    if (event.code === "Escape") {
      // The open menu closes itself; the selection stays.
      if (document.querySelector(":popover-open")) return;
      if (marked) chosen = null;
      else if (faces.length) faces = [];
      else choose(null);
      return;
    }
    // With faces chosen, Delete would be expected to remove those, not the part. While
    // painting nothing shows which part is chosen.
    if (event.code === "Delete") {
      if (marked) removeSticker();
      else if (!faces.length && tool !== "paint") remove();
      return;
    }
    const picked = tools[["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6"].indexOf(event.code)];
    if (picked && !event.ctrlKey) return void pickTool(picked.tool);
    if (!event.ctrlKey || event.altKey) return;
    // `code` names the physical key, so these work in any keyboard language.
    const action = {
      KeyA: selectAll,
      KeyD: duplicate,
      KeyG: () => groupKey(event.shiftKey),
      KeyN: newProject,
      KeyO: openProject,
      KeyS: () => saveProject(event.shiftKey),
      KeyZ: () => step(event.shiftKey ? "redo" : "undo"),
      KeyY: () => step("redo"),
    }[event.code];
    if (!action) return;
    event.preventDefault();
    action();
  }

  const icon = { size: 18, strokeWidth: 1.75, "aria-hidden": true } as const;

  function css(color: [number, number, number]) {
    return `rgb(${color.map((c) => Math.round(c * 255)).join(" ")})`;
  }
</script>

<svelte:window onkeydown={hotkey} />

<div class={["app", { animating }]}>
  <header class="card">
    <div class="file">
      <button title="Start an empty project (Ctrl+N)" onclick={newProject}><FilePlus {...icon} />New</button>
      <button title="Open a project (Ctrl+O)" onclick={openProject}><FolderOpen {...icon} />Open</button>
      <button title="Save the project (Ctrl+S, or Ctrl+Shift+S to choose another file)" onclick={() => saveProject()}>
        <Save {...icon} />Save
      </button>
      <h1 title={current.path ?? "Not saved to a file yet"}>
        {title}{#if current.unsaved}<span class="unsaved">, unsaved changes</span>{/if}
      </h1>
    </div>
    <div class="modes" role="group" aria-label="Mode">
      <button title="Shape and colour the parts" aria-pressed={!animating} onclick={() => setMode(false)}>
        <Shapes {...icon} />Model
      </button>
      <button title="Pose the bones and make them move" aria-pressed={animating} onclick={() => setMode(true)}>
        <Clapperboard {...icon} />Animate
      </button>
    </div>
    <div class="history">
      <button
        title="Take back the last change (Ctrl+Z)"
        aria-label="Undo"
        disabled={!current.canUndo}
        onclick={() => step("undo")}
      >
        <Undo2 {...icon} />
      </button>
      <button
        title="Bring the change back (Ctrl+Y)"
        aria-label="Redo"
        disabled={!current.canRedo}
        onclick={() => step("redo")}
      >
        <Redo2 {...icon} />
      </button>
      <button class="export" title="Make a GLB or FBX file for a game engine" disabled={!drawable} onclick={exportModel}>
        <Download {...icon} />Export
      </button>
    </div>
  </header>

  <main class="card" bind:this={stage}>
    {#if !animating}
      <div class="tools" role="toolbar" aria-label="Tools" aria-orientation="vertical">
        <button class="add" title="Add a shape" popovertarget="add-shape"><Plus {...icon} />Add</button>
        {#each tools as t (t.tool)}
          <button class={{ group: t.group }} title={t.tip} aria-pressed={tool === t.tool} onclick={() => pickTool(t.tool)}>
            <t.icon {...icon} />{t.label}
          </button>
        {/each}
      </div>
      <div id="add-shape" class="card menu" popover bind:this={shapeMenu}>
        <AddShapes {add} />
        <button class="from-file" title="Copy the parts of another project into this one" onclick={insertModel}>
          <FolderOpen {...icon} />Model from file
        </button>
      </div>
    {/if}
  </main>

  <div class="side">
    <nav class="card" aria-label={animating ? "Bones" : "Parts"}>
      {#if animating}
        <Bones bones={current.bones} selected={boneName} {height} choose={(name) => (boneName = name)} {change} />
      {:else}
        <h2>Parts</h2>
        {#if current.parts.length}
          {#snippet row(p: Part, alone: boolean)}
            <button
              class="part"
              aria-pressed={picked.includes(p.name)}
              data-primary={p.name === selected || null}
              title="Select {p.name}. Shift-click selects more."
              onclick={(event) => choose(p.name, null, event.shiftKey || event.ctrlKey, alone)}
            >
              <span class="swatch" style:background={css(p.color)}></span>
              <span class="name">{alone && p.name.startsWith(`${p.group} `) ? p.name.slice(p.group!.length + 1) : p.name}</span>
            </button>
          {/snippet}
          <ul>
            {#each rows as r (r.part ? `part ${r.part.name}` : `group ${r.group}`)}
              <li>
                {#if r.part}
                  {@render row(r.part, false)}
                {:else}
                  {const shown = $derived(unfolded.includes(r.group))}
                  <div class="group">
                    <button
                      class="fold"
                      aria-expanded={shown}
                      aria-label="Parts of {r.group}"
                      title={shown ? "Hide its parts" : "Show its parts"}
                      onclick={() => toggle(r.group)}
                    >
                      <ChevronRight {...icon} />
                    </button>
                    <button
                      class="part"
                      aria-pressed={r.members.every((m) => picked.includes(m.name))}
                      title="Select the group {r.group}"
                      onclick={(event) => chooseGroup(r.members, event.shiftKey || event.ctrlKey)}
                    >
                      <span class="name">{r.group}</span>
                      <span class="count">{r.members.length}</span>
                    </button>
                  </div>
                  {#if shown}
                    <ul class="members">
                      {#each r.members as m (m.name)}
                        <li>{@render row(m, true)}</li>
                      {/each}
                    </ul>
                  {/if}
                {/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p>No parts yet.</p>
        {/if}
      {/if}
    </nav>

    <aside class="card" aria-label="Selection">
      {#if animating}
        {#if bone}
          <h2>{bone.name}</h2>
          <p class="turns">
            {#each ["X", "Y", "Z"] as axis, i}
              <span>Turn {axis}: {+rotation[i].toFixed(1)}°</span>
            {/each}
          </p>
          <p>{attached.length ? `Moves ${attached.join(", ")}.` : "No part is attached. Attach one in Model."}</p>
          <button
            class="straighten"
            title="Put this bone back to rest at the playhead"
            disabled={!clip || playing || rotation.every((angle) => !angle)}
            onclick={straighten}
          >
            Straighten
          </button>
        {:else}
          <p>Select a bone to see how far it is turned.</p>
        {/if}
      {:else if tool === "paint"}
        <PaintPanel
          bind:brush
          bind:chosen
          {part}
          pictures={current.pictures}
          sticker={stickerPart && sticker ? { part: stickerPart.name, sticker } : null}
          {change}
          {preview}
          {commit}
          {addPicture}
          {removeSticker}
        />
      {:else if chosenParts.length > 1}
        <SelectionPanel document={current} parts={chosenParts} {change} {regroup} {duplicate} {remove} />
      {:else if part}
        <Inspector
          bind:this={inspector}
          bind:dragging={inspectorDragging}
          document={current}
          {part}
          shown={previewed?.find((p) => p.name === selected) ?? part}
          {change}
          {preview}
          {commit}
          {renamed}
          {regroup}
          {duplicate}
          {remove}
        />
      {:else}
        <p>Select a part to change its name, transform, colour and bone.</p>
      {/if}
    </aside>
  </div>

  {#if animating}
    <section class="card timeline" aria-label="Timeline">
      <Timeline
        bind:this={timeline}
        bind:dragging={timelineDragging}
        clips={current.clips}
        {clip}
        {time}
        {playing}
        bones={current.bones.length > 0}
        choose={chooseClip}
        create={createClip}
        {change}
        {seek}
        play={togglePlay}
        {addKey}
        {removeKey}
      />
    </section>
  {/if}

  <footer role="status" class={{ failed: notice?.failed }}>{notice?.text ?? hint}</footer>
</div>

<style>
  :global(:root) {
    --ground: #070605;
    --surface: #100e0b;
    --raised: #1a1712;
    --high: #2a251d;
    --text: #f3f0ea;
    --muted: #aca59a;
    --accent: #d0902f;
    --error: #e5604d;
    color-scheme: dark;
    scrollbar-color: var(--high) transparent;
  }

  :global(body) {
    margin: 0;
    overflow: hidden;
    background: var(--ground);
    color: var(--text);
    font:
      13px "Segoe UI Variable Text",
      "Segoe UI Variable",
      "Segoe UI",
      sans-serif;
    font-variant-numeric: tabular-nums;
    user-select: none;
  }

  :global(::selection) {
    background: var(--high);
  }

  .app {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 280px;
    grid-template-rows: auto minmax(0, 1fr) auto;
    gap: 8px;
    height: 100vh;
    box-sizing: border-box;
    padding: 8px 8px 0;
  }

  .card {
    border-radius: 14px;
    background: var(--surface);
  }

  .app.animating {
    grid-template-rows: auto minmax(0, 1fr) auto auto;
  }

  .timeline {
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
  }

  .modes,
  .file,
  .history {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .history {
    justify-content: flex-end;
  }

  .export {
    margin-left: 12px;
  }

  header button,
  .add,
  .tools button {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
  }

  .turns {
    display: grid;
  }

  .straighten {
    margin: 0 8px;
  }

  :global(input:not([type="color"], [type="checkbox"], [type="range"])),
  :global(select) {
    box-sizing: border-box;
    min-height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
    color: inherit;
    font: inherit;
    user-select: text;
  }

  :global(input:focus-visible),
  :global(select:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: -2px;
  }

  header {
    grid-column: 1 / -1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
    align-items: center;
    gap: 12px;
    padding: 6px;
  }

  h1 {
    margin: 0 10px;
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    color: var(--muted);
    font-weight: 400;
  }

  :global(button) {
    min-width: 34px;
    min-height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 10px;
    background: var(--raised);
    color: inherit;
    font: inherit;
  }

  :global(button:hover:enabled) {
    background: var(--high);
  }

  :global(button:active:enabled) {
    background: #383126;
  }

  :global(button:disabled) {
    background: transparent;
    color: #6f695f;
  }

  :global(button:focus-visible) {
    outline: 2px solid var(--text);
    outline-offset: -2px;
  }

  nav,
  aside {
    scrollbar-width: thin;
    overflow-y: auto;
    padding: 12px 8px;
  }

  h2 {
    margin: 0 8px 8px;
    font-size: 15px;
    font-weight: 600;
  }

  nav p,
  aside p {
    margin: 0 8px;
    color: var(--muted);
    line-height: 1.5;
  }

  aside p {
    margin-bottom: 10px;
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
  }

  nav {
    flex: 0 1 auto;
    max-height: 32%;
  }

  aside {
    flex: 1;
    min-height: 0;
  }

  nav :global(h2) {
    position: sticky;
    top: -12px;
    z-index: 1;
    margin: -12px 0 0;
    padding: 12px 8px 8px;
    background: var(--surface);
  }

  .group {
    display: flex;
    gap: 2px;
  }

  .group .fold {
    display: grid;
    flex: none;
    place-items: center;
    width: 34px;
    padding: 0;
    background: none;
  }

  .group .fold[aria-expanded="true"] :global(svg) {
    transform: rotate(90deg);
  }

  .group .part {
    flex: 1;
    min-width: 0;
  }

  .count {
    margin-left: auto;
    color: var(--muted);
  }

  .members {
    margin: 2px 0 0 36px;
  }

  .from-file {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 8px;
    width: 100%;
    margin-top: 6px;
  }

  nav ul :global(button) {
    scroll-margin-top: 42px;
  }

  /* A bone has little to say, so the bone list gets the room. */
  .animating nav {
    flex: 1;
    max-height: none;
    min-height: 0;
  }

  .animating aside {
    flex: none;
    max-height: 45%;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .part {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 0 10px;
    background: transparent;
    text-align: left;
  }

  .tools {
    position: absolute;
    top: 8px;
    left: 8px;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px;
    border-radius: 14px;
    background: var(--surface);
  }

  .tools button {
    flex-direction: column;
    gap: 3px;
    width: 58px;
    height: 50px;
    padding: 0;
    background: transparent;
    font-size: 11px;
  }

  .tools button:hover {
    background: var(--high);
  }

  .tools .add {
    background: var(--raised);
  }

  .tools .group {
    margin-top: 10px;
  }

  .menu {
    position: fixed;
    /* Beside the Add button; anchor positioning is missing from WebKitGTK. */
    inset: 70px auto auto 88px;
    margin: 0;
    padding: 8px;
    border: 1px solid var(--high);
    color: var(--text);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.5);
  }

  .modes button[aria-pressed="true"],
  .tools button[aria-pressed="true"],
  .part[aria-pressed="true"],
  .part[aria-pressed="true"]:hover {
    background: var(--high);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .swatch {
    display: inline-block;
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 4px;
    box-shadow: inset 0 0 0 1px rgb(243 240 234 / 0.25);
    vertical-align: -2px;
  }

  main {
    position: relative;
    overflow: hidden;
  }

  main :global(canvas) {
    position: absolute;
    inset: 0;
    display: block;
    touch-action: none;
  }

  footer {
    grid-column: 1 / -1;
    padding: 0 8px 8px;
    overflow: hidden;
    color: var(--muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  footer.failed {
    color: var(--error);
    user-select: text;
    white-space: normal;
  }
</style>
