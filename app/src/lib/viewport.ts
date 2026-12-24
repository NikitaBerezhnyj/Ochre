import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { LineMaterial } from "three/addons/lines/LineMaterial.js";
import { LineSegments2 } from "three/addons/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/addons/lines/LineSegmentsGeometry.js";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import { nearest } from "./animation";
import { brushRim, createStroke, type Brush, type Drag, type Spot } from "./brush";
import type { Bone, Command, Loop, Part, Sticker, Vector } from "./document";
import { corners, moveSticker, newSticker, sizeSticker, stickerAt, type Chosen } from "./sticker";

// The light of crates/render, so that the window looks like the images an AI gets.
const vertexShader = `
  varying vec3 facing;
  varying vec2 place;
  void main() {
    place = uv;
    facing = normalMatrix * normal;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;
const fragmentShader = `
  uniform vec3 color;
  #ifdef PAINTED
  uniform sampler2D map;
  #endif
  varying vec3 facing;
  varying vec2 place;
  void main() {
    vec3 n = normalize(facing);
    if (!gl_FrontFacing) n = -n;
    float shade = 0.35 + 0.65 * (0.5 + 0.5 * dot(n, vec3(-0.398, 0.597, 0.697)));
    #ifdef PAINTED
    // The texture already has the material's colour under the paint.
    vec3 base = texture2D(map, place).rgb;
    #else
    vec3 base = color;
    #endif
    gl_FragColor = vec4(base * shade, 1.0);
  }
`;

const ACCENT = "#d0902f";

export type Tool = "move" | "turn" | "size" | "pull" | "cut" | "paint";

export type Events = {
  /** `alone` means this part and not its group. */
  pick: (part: string | null, face: number | null, add: boolean, alone?: boolean) => void;
  /** The parts wholly inside a box drawn over the view. */
  boxed: (parts: string[]) => void;
  /** How far `face` moves when `faces` are pulled out by 1, or null if they cannot be. */
  pullAxis: (part: string, faces: number[], face: number) => Promise<Vector | null>;
  /** The loop cut across the edge of `face` nearest to `point`; rejects if there is none. */
  loopAt: (part: string, face: number, point: Vector) => Promise<Loop>;
  /** A click with the Cut tool. */
  cut: (part: string, face: number, point: Vector) => void;
  /** How to paint now. */
  brush: () => Brush;
  /** A drag or a click painted on this part. */
  painted: (part: string) => void;
  /** A sticker was taken hold of or made. */
  chose: (sticker: Chosen) => void;
  /** A drag is under way and would do this. */
  preview: (commands: Command[]) => void;
  /** A drag ended; null means that nothing changed. */
  commit: (commands: Command[] | null) => void;
  /** A click while posing; `part` is set when a part was hit instead of a joint. */
  pickBone: (bone: string | null, part: string | null) => void;
  /** The commands that give the selected bone this rotation. */
  turn: (rotation: Vector) => Command[];
};

/** The skeleton as it is posed, which puts the viewport into posing. */
export type Rig = {
  bones: Bone[];
  /** One per bone. */
  matrices: number[][];
  selected: string | null;
  /** Of the selected bone, in degrees. */
  rotation: Vector;
  /** Whether the selected bone can be turned now. */
  posable: boolean;
};

type Pull = {
  pointer: number;
  part: string;
  faces: number[];
  face: number;
  from: THREE.Vector3;
  start: PointerEvent;
  latest: PointerEvent;
  axis: Vector | null;
  distance: number;
};

export function createViewport(container: HTMLElement, events: Events) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(window.devicePixelRatio);
  const canvas = renderer.domElement;
  container.append(canvas);

  const scene = new THREE.Scene();
  scene.add(new THREE.GridHelper(10, 20, "#6b6252", "#353027"));
  const model = new THREE.Group();
  const outline = new THREE.Group();
  const joints = new THREE.Group();
  const guide = new THREE.Group();
  // Apart from the guide, which is cleared whenever the parts are shown again.
  const ring = new THREE.Group();
  scene.add(model, outline, joints, guide, ring);

  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
  const controls = new OrbitControls(camera, canvas);

  const dot = document.createElement("canvas");
  dot.width = dot.height = 32;
  const paint = dot.getContext("2d")!;
  paint.arc(16, 16, 12, 0, 2 * Math.PI);
  paint.fillStyle = "#fff";
  paint.fill();
  paint.lineWidth = 4;
  paint.strokeStyle = "#070605";
  paint.stroke();
  const roundDot = new THREE.CanvasTexture(dot);

  // The gizmo drags a stand-in, because the meshes are replaced while it is dragged.
  // The hinge gives it the axes of the parent bone, which a pose turns about.
  const hinge = new THREE.Object3D();
  const proxy = new THREE.Object3D();
  // ochre-core turns about X, then Y, then Z.
  proxy.rotation.order = "ZYX";
  hinge.add(proxy);
  scene.add(hinge);
  const gizmo = new TransformControls(camera, canvas);
  gizmo.setTranslationSnap(0.01);
  gizmo.setRotationSnap(THREE.MathUtils.degToRad(5));
  gizmo.setScaleSnap(0.05);
  scene.add(gizmo.getHelper());

  /** The chosen part, or the last of several. */
  let selected: Part | undefined;
  let together: Part[] = [];
  /** The middle of several chosen parts, which they turn and grow about. */
  const centre = new THREE.Vector3();
  let faces: number[] = [];
  let tool: Tool = "move";
  let turning: Command[] | null = null;
  let rig: Rig | null = null;
  /** The rotation of the dragged bone at the start and now. */
  let turnedFrom: Vector = [0, 0, 0];
  let turnedTo: Vector = turnedFrom;
  let pull: Pull | null = null;
  /** A drag with the Paint tool. `x` and `y` are where the pointer was last. */
  let painting: {
    stroke: Drag;
    x: number;
    y: number;
    /** A press has to travel before it moves a sticker, or a click would nudge it. */
    still?: boolean;
    /** Set when a corner is dragged, to say what the pointer asks for. */
    resize?: (event: Pointer) => Command;
  } | null = null;
  /** The sticker that has a frame and handles. */
  let marked: Chosen | null = null;

  let pending = 0;
  const draw = () => {
    pending ||= requestAnimationFrame(() => {
      pending = 0;
      renderer.render(scene, camera);
    });
  };
  controls.addEventListener("change", draw);
  gizmo.addEventListener("change", draw);

  const resize = new ResizeObserver(() => {
    const { clientWidth: width, clientHeight: height } = container;
    renderer.setSize(width, height);
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
    draw();
  });
  resize.observe(container);

  const round = (value: number) => +value.toFixed(3);

  /** What the gizmo has done to the part, or null if it is back where it was. */
  function moved(): Command[] | null {
    if (rig) {
      const { x, y, z } = proxy.rotation;
      const degrees = [x, y, z].map(THREE.MathUtils.radToDeg) as Vector;
      // A turn past 180 degrees is followed step by step to keep its direction. Shorter
      // ones are not: near 90 degrees of Y the steps can wander onto wild angles.
      // The typings leave out how far the gizmo has turned.
      const { rotationAngle } = gizmo as unknown as { rotationAngle: number };
      turnedTo = nearest(degrees, Math.abs(rotationAngle) > Math.PI ? turnedTo : turnedFrom);
      return turnedTo.some((value, i) => Math.abs(value - turnedFrom[i]) > 0.001) ? events.turn(turnedTo) : null;
    }
    if (together.length > 1) return movedGroup();
    const command: Command = { type: "set_part_transform", name: selected!.name };
    let now: number[] = [];
    let before: number[] = [];
    if (tool === "move") {
      before = selected!.position;
      command.position = now = proxy.position.toArray().map(round);
    }
    if (tool === "turn") {
      const { x, y, z } = proxy.rotation;
      before = selected!.rotation;
      command.rotation = now = [x, y, z].map((angle) => round(THREE.MathUtils.radToDeg(angle)));
    }
    if (tool === "size") {
      // Dragging through the middle must not turn the part inside out.
      before = selected!.scale;
      command.scale = now = proxy.scale.toArray().map((factor, i) => {
        const sign = Math.sign(selected!.scale[i]) || 1;
        return sign * Math.max(round(factor * sign), 0.05);
      });
    }
    return now.some((value, i) => Math.abs(value - before[i]) > 0.001) ? [command] : null;
  }

  /** A sheared part cannot be stored, so several parts only grow evenly. */
  function movedGroup(): Command[] | null {
    const shift = proxy.position.clone().sub(centre);
    const turn = proxy.quaternion;
    const factor = Math.max(
      proxy.scale.toArray().reduce((most, f) => (Math.abs(f - 1) > Math.abs(most - 1) ? f : most), 1),
      0.05,
    );
    const still = tool === "move" ? shift.length() < 0.001 : tool === "turn" ? turn.angleTo(new THREE.Quaternion()) < 0.001 : Math.abs(factor - 1) < 0.001;
    if (still) return null;
    return together.map((part) => {
      const at = new THREE.Vector3(...part.position);
      const command: Command = { type: "set_part_transform", name: part.name };
      if (tool === "move") at.add(shift);
      if (tool === "turn") {
        at.sub(centre).applyQuaternion(turn).add(centre);
        const [x, y, z] = part.rotation.map(THREE.MathUtils.degToRad);
        const facing = new THREE.Quaternion().setFromEuler(new THREE.Euler(x, y, z, "ZYX")).premultiply(turn);
        const angles = new THREE.Euler().setFromQuaternion(facing, "ZYX");
        command.rotation = [angles.x, angles.y, angles.z].map((angle) => round(THREE.MathUtils.radToDeg(angle)));
      }
      if (tool === "size") {
        at.sub(centre).multiplyScalar(factor).add(centre);
        command.scale = part.scale.map((s) => round(s * factor));
      }
      command.position = at.toArray().map(round);
      return command;
    });
  }

  gizmo.addEventListener("dragging-changed", (event) => (controls.enabled = !event.value));
  gizmo.addEventListener("mouseDown", () => {
    if (rig) turnedFrom = turnedTo = [...rig.rotation];
  });
  gizmo.addEventListener("objectChange", () => {
    turning = moved();
    // Back at the start there is nothing to apply, but the last preview must still go.
    events.preview(turning ?? []);
  });
  gizmo.addEventListener("mouseUp", () => {
    events.commit(turning);
    turning = null;
  });

  type Pointer = { clientX: number; clientY: number };

  function rayAt(event: Pointer) {
    const box = canvas.getBoundingClientRect();
    const at = new THREE.Vector2(
      ((event.clientX - box.left) / box.width) * 2 - 1,
      1 - ((event.clientY - box.top) / box.height) * 2,
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(at, camera);
    return ray;
  }

  function hitAt(event: Pointer) {
    const hit = rayAt(event).intersectObjects(model.children)[0];
    if (!hit) return null;
    const mesh = hit.object as THREE.Mesh;
    const part = mesh.userData.part as Part;
    const bone = rig && part.bends.length ? boneAt(mesh, hit.faceIndex!) : part.bone;
    return { part: part.name, face: part.faces[hit.faceIndex!], point: hit.point, bone };
  }

  function spotAt(event: Pointer): Spot | null {
    const hit = rayAt(event).intersectObjects(model.children)[0];
    if (!hit) return null;
    const part = hit.object.userData.part as Part;
    return { part, face: part.faces[hit.faceIndex!], point: hit.point, normal: hit.face!.normal };
  }

  function unring() {
    if (!ring.children.length) return;
    clear(ring);
    draw();
  }

  /** Shows where the brush would paint. */
  function outlineBrush(event: Pointer) {
    const brush = events.brush();
    const dabs = brush.mode === "brush" || brush.mode === "erase";
    const spot = !rig && tool === "paint" && dabs ? spotAt(event) : null;
    if (!spot) return unring();
    clear(ring);
    // Dark under light, to be seen on any paint.
    for (const [color, size] of [["#070605", 1.06], ["#f3f0ea", 1]] as const) {
      const geometry = new THREE.BufferGeometry().setFromPoints(brushRim(spot, brush.radius * size));
      const material = new THREE.LineBasicMaterial({ color, depthTest: false, transparent: true });
      const rim = new THREE.LineLoop(geometry, material);
      rim.renderOrder = 4;
      ring.add(rim);
    }
    draw();
  }

  /** How far apart two points can be on a surface `pixels` apart on screen, seen at a slant. */
  const reachOf = (pixels: number, at: THREE.Vector3) =>
    (6 * pixels * 2 * camera.position.distanceTo(at) * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) /
    canvas.clientHeight;

  const sticking = () => {
    const brush = events.brush();
    return !rig && tool === "paint" && brush.mode === "picture" && !brush.repeat;
  };

  function markedSticker() {
    const mesh = model.children.find((m) => m.name === marked?.part);
    return (mesh?.userData.part as Part | undefined)?.stickers.find((s) => s.name === marked!.sticker);
  }

  /** Where a point of the model is on the page. */
  function onScreen(point: THREE.Vector3) {
    const box = canvas.getBoundingClientRect();
    const at = point.project(camera);
    return new THREE.Vector2(box.left + ((at.x + 1) / 2) * box.width, box.top + ((1 - at.y) / 2) * box.height);
  }

  /** The chosen sticker, if the pointer is on one of its handles. */
  function handleAt({ clientX, clientY }: Pointer) {
    const sticker = sticking() ? markedSticker() : undefined;
    const at = new THREE.Vector2(clientX, clientY);
    return sticker && corners(sticker).some((c) => onScreen(c).distanceTo(at) <= 10) ? sticker : null;
  }

  function resizer(part: string, sticker: Sticker, event: Pointer) {
    const middle = corners(sticker)
      .reduce((sum, corner) => sum.add(corner), new THREE.Vector3())
      .divideScalar(4);
    const centre = onScreen(middle);
    const reach = (at: Pointer) => centre.distanceTo(new THREE.Vector2(at.clientX, at.clientY));
    const from = reach(event);
    return (to: Pointer) => sizeSticker(part, sticker, reach(to) / from);
  }

  /** Begins what a press with the Paint tool does, if it is on something to do it to. */
  function press(event: PointerEvent) {
    const brush = events.brush();
    const held = handleAt(event);
    if (held) {
      const { part, sticker } = marked!;
      const stroke: Drag = { name: part, commands: [], add: () => false };
      return { stroke, sticker, still: true, resize: resizer(part, held, event) };
    }
    const spot = spotAt(event);
    if (!spot) return null;
    if (brush.mode === "picture") {
      const under = brush.repeat ? undefined : stickerAt(spot);
      if (under) {
        const stroke = moveSticker(under, spot);
        return { stroke, sticker: stroke.sticker, still: true };
      }
      if (!brush.picture) return null;
    }
    const added = sticking() ? newSticker(brush, spot.part) : null;
    const stroke = added ?? createStroke(brush, spot.part);
    stroke.add(spot, 0);
    return { stroke, sticker: added?.sticker };
  }

  /** Paints along the pointer's way since it was last seen, in steps too small to miss a surface. */
  function brushTo(event: Pointer) {
    const { stroke, x, y, still, resize } = painting!;
    const distance = Math.hypot(event.clientX - x, event.clientY - y);
    if (still && distance <= 4) return;
    painting!.still = false;
    if (resize) {
      stroke.commands[0] = resize(event);
      return events.preview(stroke.commands);
    }
    const steps = Math.max(Math.ceil(distance / 3), 1);
    let changed = false;
    for (let i = 1; i <= steps; i++) {
      const clientX = x + ((event.clientX - x) * i) / steps;
      const clientY = y + ((event.clientY - y) * i) / steps;
      const spot = spotAt({ clientX, clientY });
      changed = stroke.add(spot, spot ? reachOf(distance / steps, spot.point) : 0) || changed;
    }
    Object.assign(painting!, { x: event.clientX, y: event.clientY });
    if (changed) events.preview(stroke.commands);
  }

  function endPaint(keep: boolean) {
    if (!painting) return;
    const { stroke } = painting;
    painting = null;
    controls.enabled = true;
    const made = keep && stroke.commands.length > 0;
    events.commit(made ? stroke.commands : null);
    if (keep) events.painted(stroke.name);
  }

  /** The joint drawn within a few pixels of the pointer. */
  function jointAt(event: PointerEvent) {
    const box = canvas.getBoundingClientRect();
    let found: string | null = null;
    let reach = 10;
    rig!.bones.forEach((bone, i) => {
      const at = headOf(bone, i).project(camera);
      const away = Math.hypot(
        box.left + ((at.x + 1) / 2) * box.width - event.clientX,
        box.top + ((1 - at.y) / 2) * box.height - event.clientY,
      );
      if (away < reach) [found, reach] = [bone.name, away];
    });
    return found;
  }

  /** Counts what was asked of the pointer, so that late answers are dropped. */
  let aimed = 0;

  function unaim() {
    aimed++;
    if (!guide.children.length) return;
    clear(guide);
    draw();
  }

  /** Previews the loop cut under the pointer. */
  function aim(event: PointerEvent) {
    const hit = !rig && tool === "cut" && !event.buttons ? hitAt(event) : null;
    if (!hit) return unaim();
    const asked = ++aimed;
    events.loopAt(hit.part, hit.face, hit.point.toArray()).then(
      ({ lines }) => {
        if (asked !== aimed) return;
        clear(guide);
        const geometry = new LineSegmentsGeometry().setPositions(lines);
        // The faint second pass shows how the loop goes round the back.
        for (const [opacity, depthTest] of [[1, true], [0.35, false]] as const) {
          // Wide, as a one pixel line of the accent is lost on a light part.
          const material = new LineMaterial({ color: ACCENT, linewidth: 3, transparent: true, opacity, depthTest });
          const segments = new LineSegments2(geometry, material);
          segments.renderOrder = 1;
          guide.add(segments);
        }
        draw();
      },
      () => asked === aimed && unaim(),
    );
  }

  function selectedFaceAt(event: PointerEvent) {
    if (rig || tool !== "pull" || !selected) return null;
    const hit = hitAt(event);
    return hit && hit.part === selected.name && faces.includes(hit.face) ? hit : null;
  }

  /** How far the pointer has pulled, in the part's own units. */
  function pulled({ axis, from, start, latest }: Pull) {
    const along = new THREE.Vector3(...axis!);
    const length = along.length();
    along.divideScalar(length);
    // The point on the axis nearest to what the pointer looks at.
    const reach = (event: PointerEvent) => {
      const { origin, direction } = rayAt(event).ray;
      const offset = from.clone().sub(origin);
      const alike = along.dot(direction);
      return (alike * direction.dot(offset) - along.dot(offset)) / (1 - alike * alike);
    };
    const view = from.clone().sub(camera.position).normalize();
    let travel: number;
    if (Math.abs(along.dot(view)) > 0.95) {
      // Seen end on, the axis is a dot, so moving up pulls instead.
      const perPixel =
        (2 * camera.position.distanceTo(from) * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) /
        canvas.clientHeight;
      travel = (start.clientY - latest.clientY) * perPixel;
    } else {
      travel = reach(latest) - reach(start);
    }
    return round(Math.round(travel * 100) / 100 / length);
  }

  function extrude({ part, faces, distance }: Pull): Command[] {
    return [{ type: "extrude_faces", name: part, faces, distance }];
  }

  function drag() {
    if (!pull?.axis) return;
    const { start, latest } = pull;
    if (!pull.distance && Math.hypot(latest.clientX - start.clientX, latest.clientY - start.clientY) <= 4) return;
    const distance = pulled(pull);
    if (distance === pull.distance) return;
    pull.distance = distance;
    events.preview(distance ? extrude(pull) : []);
  }

  function endPull(keep: boolean) {
    if (!pull) return;
    const ended = pull;
    pull = null;
    controls.enabled = true;
    canvas.style.cursor = "";
    events.commit(keep && ended.distance ? extrude(ended) : null);
  }

  let pressed: { event: PointerEvent; onGizmo: boolean } | null = null;

  /** A Shift-drag that selects with a box; `from` is where it started. */
  let box: { from: PointerEvent; to: PointerEvent } | null = null;
  const frameOfBox = document.createElement("div");
  Object.assign(frameOfBox.style, {
    position: "fixed",
    border: "1px solid var(--accent)",
    background: "rgb(208 144 47 / 0.12)",
    pointerEvents: "none",
    display: "none",
  });
  container.append(frameOfBox);

  const boxed = () => box && Math.hypot(box.to.clientX - box.from.clientX, box.to.clientY - box.from.clientY) > 4;

  function drawBox() {
    const { from, to } = box!;
    Object.assign(frameOfBox.style, {
      display: boxed() ? "block" : "none",
      left: `${Math.min(from.clientX, to.clientX)}px`,
      top: `${Math.min(from.clientY, to.clientY)}px`,
      width: `${Math.abs(to.clientX - from.clientX)}px`,
      height: `${Math.abs(to.clientY - from.clientY)}px`,
    });
  }

  /** The parts whose every corner is inside the box. */
  function insideBox() {
    const { from, to } = box!;
    const view = canvas.getBoundingClientRect();
    const [left, right] = [from.clientX, to.clientX].sort((a, b) => a - b);
    const [top, bottom] = [from.clientY, to.clientY].sort((a, b) => a - b);
    const point = new THREE.Vector3();
    return model.children.flatMap((mesh) => {
      const part = mesh.userData.part as Part | undefined;
      if (!part?.positions.length) return [];
      for (let i = 0; i < part.positions.length; i += 3) {
        point.fromArray(part.positions, i).project(camera);
        const x = view.left + ((point.x + 1) / 2) * view.width;
        const y = view.top + ((1 - point.y) / 2) * view.height;
        if (Math.abs(point.z) > 1 || x < left || x > right || y < top || y > bottom) return [];
      }
      return [part.name];
    });
  }

  function endBox(keep: boolean) {
    if (!box) return;
    if (keep && boxed()) events.boxed(insideBox());
    box = null;
    frameOfBox.style.display = "none";
    controls.enabled = true;
  }

  // Before OrbitControls, so that a press on a selected face does not turn the view.
  canvas.addEventListener(
    "pointerdown",
    (event) => {
      (document.activeElement as HTMLElement | null)?.blur();
      // A press beside the model is left to turn the view.
      const taken = !rig && tool === "paint" && event.button === 0 ? press(event) : null;
      if (taken) {
        controls.enabled = false;
        canvas.setPointerCapture(event.pointerId);
        const { sticker, ...drag } = taken;
        painting = { ...drag, x: event.clientX, y: event.clientY };
        if (sticker) events.chose({ part: drag.stroke.name, sticker });
        if (drag.stroke.commands.length) events.preview(drag.stroke.commands);
        return;
      }
      const manyParts = !rig && (tool === "move" || tool === "turn" || tool === "size");
      if (manyParts && event.button === 0 && event.shiftKey && gizmo.axis === null) {
        controls.enabled = false;
        canvas.setPointerCapture(event.pointerId);
        box = { from: event, to: event };
        return;
      }
      const hit = event.button === 0 && !event.shiftKey ? selectedFaceAt(event) : null;
      if (!hit) return;
      controls.enabled = false;
      canvas.setPointerCapture(event.pointerId);
      canvas.style.cursor = "grabbing";
      const started: Pull = {
        pointer: event.pointerId,
        part: hit.part,
        faces: [...faces],
        face: hit.face,
        from: hit.point,
        start: event,
        latest: event,
        axis: null,
        distance: 0,
      };
      pull = started;
      events.pullAxis(started.part, started.faces, started.face).then((axis) => {
        started.axis = axis;
        if (pull === started) drag();
      });
    },
    { capture: true },
  );
  canvas.addEventListener("pointerdown", (event) => {
    // A press that paints is not also a click that chooses.
    pressed = painting ? null : { event, onGizmo: gizmo.axis !== null };
  });
  canvas.addEventListener("pointermove", (event) => {
    if (box) {
      box.to = event;
      drawBox();
    } else if (painting) {
      brushTo(event);
      outlineBrush(event);
    } else if (pull) {
      pull.latest = event;
      drag();
    } else {
      if (event.buttons) unring();
      else outlineBrush(event);
      canvas.style.cursor = cursorAt(event);
      aim(event);
    }
  });
  function cursorAt(event: PointerEvent) {
    if (!event.buttons && handleAt(event)) return "nwse-resize";
    if (!event.buttons && sticking()) {
      const spot = spotAt(event);
      if (spot && stickerAt(spot)) return "grab";
    }
    if (!rig && (tool === "cut" || tool === "paint")) return "crosshair";
    return !event.buttons && selectedFaceAt(event) ? "grab" : "";
  }
  canvas.addEventListener("pointerleave", () => {
    unaim();
    unring();
  });
  controls.addEventListener("start", unaim);
  canvas.addEventListener("dblclick", (event) => {
    if (rig || gizmo.axis !== null || !(tool === "move" || tool === "turn" || tool === "size")) return;
    const hit = hitAt(event);
    if (hit) events.pick(hit.part, hit.face, false, true);
  });
  canvas.addEventListener("pointercancel", () => {
    endBox(false);
    endPaint(false);
    endPull(false);
  });
  canvas.addEventListener("pointerup", (event) => {
    const start = pressed;
    pressed = null;
    const dragged = !!pull?.distance;
    endBox(true);
    endPaint(true);
    endPull(true);
    // A press that moved was turning the view or dragging, not choosing.
    if (
      dragged ||
      !start ||
      start.onGizmo ||
      start.event.button !== 0 ||
      Math.hypot(event.clientX - start.event.clientX, event.clientY - start.event.clientY) > 4
    ) {
      return;
    }
    const joint = rig && jointAt(event);
    if (joint) return events.pickBone(joint, null);
    const hit = hitAt(event);
    if (rig) events.pickBone(hit?.bone ?? null, hit?.part ?? null);
    else if (tool === "cut" && hit) events.cut(hit.part, hit.face, hit.point.toArray());
    else events.pick(hit?.part ?? null, hit?.face ?? null, event.shiftKey || event.ctrlKey);
  });

  /** The bone that carries most of one triangle of a bending part. */
  function boneAt(mesh: THREE.Mesh, triangle: number) {
    const { joints, weights } = mesh.userData.part as Part;
    const sums = new Map<number, number>();
    for (let i = triangle * 12; i < triangle * 12 + 12; i++) {
      sums.set(joints[i], (sums.get(joints[i]) ?? 0) + weights[i]);
    }
    const most = [...sums].sort((a, b) => b[1] - a[1])[0];
    return rig!.bones[most[0]].name;
  }

  /** Whether a bone moves a mesh. */
  const carries = (mesh: THREE.Object3D, bone: string) => {
    const part = mesh.userData.part as Part;
    return part.bends.length ? part.bends.includes(bone) : part.bone === bone;
  };

  /** Puts each corner of a bending part where its bones take it, blended as in ochre-core. */
  function bend(mesh: THREE.Mesh) {
    const { positions, normals, joints, weights } = mesh.userData.part as Part;
    const point = mesh.geometry.getAttribute("position");
    const facing = mesh.geometry.getAttribute("normal");
    const blended = new THREE.Matrix4();
    const turn = new THREE.Matrix3();
    const vector = new THREE.Vector3();
    for (let corner = 0; corner < point.count; corner++) {
      const sum = new Array(16).fill(0);
      for (let i = corner * 4; i < corner * 4 + 4; i++) {
        const matrix = rig?.matrices[joints[i]] ?? blended.identity().elements;
        for (let e = 0; e < 16; e++) sum[e] += matrix[e] * weights[i];
      }
      blended.fromArray(sum);
      vector.fromArray(positions, corner * 3).applyMatrix4(blended);
      point.setXYZ(corner, vector.x, vector.y, vector.z);
      vector.fromArray(normals, corner * 3).applyMatrix3(turn.setFromMatrix4(blended)).normalize();
      facing.setXYZ(corner, vector.x, vector.y, vector.z);
    }
    point.needsUpdate = facing.needsUpdate = true;
    // Picking goes by these, which would otherwise stay where the part rested.
    mesh.geometry.computeBoundingBox();
    mesh.geometry.computeBoundingSphere();
  }

  function matrixOf(bone: string | null) {
    const index = rig?.bones.findIndex((b) => b.name === bone) ?? -1;
    const matrix = new THREE.Matrix4();
    return index < 0 || !rig!.matrices[index] ? matrix : matrix.fromArray(rig!.matrices[index]);
  }

  const headOf = (bone: Bone, index: number) => {
    const head = new THREE.Vector3(...bone.head);
    const matrix = rig!.matrices[index];
    return matrix ? head.applyMatrix4(new THREE.Matrix4().fromArray(matrix)) : head;
  };

  /** Moves every part with its bones, or back to rest. */
  function pose() {
    for (const mesh of model.children as THREE.Mesh[]) {
      const part = mesh.userData.part as Part;
      const bending = part.bends.length > 0;
      if (bending) bend(mesh);
      mesh.matrixAutoUpdate = false;
      mesh.matrix.copy(matrixOf(bending ? null : part.bone));
      mesh.matrixWorldNeedsUpdate = true;
    }
    model.updateMatrixWorld(true);
  }

  function skeleton() {
    clear(joints);
    if (!rig) return;
    const heads = rig.bones.map(headOf);
    const links = rig.bones.flatMap((bone, i) => {
      const parent = rig!.bones.findIndex((b) => b.name === bone.parent);
      return parent < 0 ? [] : [heads[parent], heads[i]];
    });
    const above = { depthTest: false, transparent: true };
    const lines = new THREE.LineSegments(
      new THREE.BufferGeometry().setFromPoints(links),
      new THREE.LineBasicMaterial({ color: "#aca59a", ...above }),
    );
    lines.renderOrder = 1;
    joints.add(lines);
    for (const chosen of [false, true]) {
      const points = heads.filter((_, i) => (rig!.bones[i].name === rig!.selected) === chosen);
      const material = new THREE.PointsMaterial({
        color: chosen ? ACCENT : "#f3f0ea",
        map: roundDot,
        size: (chosen ? 16 : 11) * window.devicePixelRatio,
        sizeAttenuation: false,
        ...above,
      });
      const dots = new THREE.Points(new THREE.BufferGeometry().setFromPoints(points), material);
      dots.renderOrder = chosen ? 3 : 2;
      joints.add(dots);
    }
  }

  function clear(group: THREE.Group) {
    for (const child of group.children as THREE.Mesh<THREE.BufferGeometry, THREE.Material>[]) {
      (child.material as Partial<THREE.ShaderMaterial>).uniforms?.map?.value?.dispose();
      child.geometry.dispose();
      child.material.dispose();
    }
    group.clear();
  }

  /** The sides of the faces, which flat ones beside each other would otherwise hide. */
  function borders(mesh: THREE.Mesh) {
    const positions = mesh.geometry.getAttribute("position").array;
    const faces = (mesh.userData.part as Part).faces;
    // A side that two triangles of one face share is inside that face.
    const sides = new Map<string, number[] | null>();
    faces.forEach((face, triangle) => {
      const corners = [0, 1, 2].map((i) => Array.from(positions.slice(triangle * 9 + i * 3, triangle * 9 + i * 3 + 3)));
      corners.forEach((from, i) => {
        const to = corners[(i + 1) % 3];
        const key = `${face} ${[String(from), String(to)].sort().join(" ")}`;
        sides.set(key, sides.has(key) ? null : [...from, ...to]);
      });
    });
    const geometry = new THREE.BufferGeometry();
    const points = [...sides.values()].flatMap((side) => side ?? []);
    geometry.setAttribute("position", new THREE.Float32BufferAttribute(points, 3));
    const material = new THREE.LineBasicMaterial({ color: "#070605", transparent: true, opacity: 0.6 });
    return new THREE.LineSegments(geometry, material);
  }

  function highlight() {
    clear(outline);
    // An outline or a highlight would cover the paint, so only a chosen sticker is framed.
    if (!rig && tool === "paint") {
      frameSticker();
      return draw();
    }
    // Cutting needs every face in sight, and the accent is left to the cut to come.
    if (!rig && tool === "cut") {
      for (const mesh of model.children as THREE.Mesh[]) {
        const lines = borders(mesh);
        lines.applyMatrix4(mesh.matrix);
        outline.add(lines);
      }
      return draw();
    }
    const meshes = (model.children as THREE.Mesh[]).filter((mesh) =>
      rig ? !!rig.selected && carries(mesh, rig.selected) : together.some((p) => p.name === mesh.name),
    );
    for (const mesh of meshes) {
      // The faint second pass shows a part that others hide.
      for (const [opacity, depthTest] of [[1, true], [0.3, false]] as const) {
        const material = new THREE.LineBasicMaterial({ color: ACCENT, transparent: true, opacity, depthTest });
        const lines = new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry, 1), material);
        lines.applyMatrix4(mesh.matrix);
        outline.add(lines);
      }
      if (rig) continue;
      const chosen: number[] = [];
      const positions = mesh.geometry.getAttribute("position").array;
      (mesh.userData.part as Part).faces.forEach((face, triangle) => {
        if (faces.includes(face)) chosen.push(...positions.slice(triangle * 9, triangle * 9 + 9));
      });
      if (chosen.length) {
        const geometry = new THREE.BufferGeometry();
        geometry.setAttribute("position", new THREE.Float32BufferAttribute(chosen, 3));
        const material = new THREE.MeshBasicMaterial({
          color: ACCENT,
          transparent: true,
          opacity: 0.65,
          side: THREE.DoubleSide,
          polygonOffset: true,
          polygonOffsetFactor: -1,
          polygonOffsetUnits: -1,
        });
        outline.add(new THREE.Mesh(geometry, material));
      }
    }
    draw();
  }

  function frameSticker() {
    const sticker = markedSticker();
    if (!sticker) return;
    const points = corners(sticker);
    const above = { depthTest: false, transparent: true };
    const geometry = new THREE.BufferGeometry().setFromPoints(points);
    const rim = new THREE.LineLoop(geometry, new THREE.LineBasicMaterial({ color: ACCENT, ...above }));
    rim.renderOrder = 2;
    const size = 12 * window.devicePixelRatio;
    const material = new THREE.PointsMaterial({ color: ACCENT, map: roundDot, size, sizeAttenuation: false, ...above });
    const handles = new THREE.Points(new THREE.BufferGeometry().setFromPoints(points), material);
    handles.renderOrder = 3;
    outline.add(rim, handles);
  }

  function mark(sticker: Chosen | null) {
    marked = sticker;
    highlight();
  }

  function show(parts: Part[]) {
    unaim();
    clear(model);
    for (const part of parts) {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", new THREE.Float32BufferAttribute(part.positions, 3));
      geometry.setAttribute("normal", new THREE.Float32BufferAttribute(part.normals, 3));
      const uniforms: Record<string, THREE.IUniform> = { color: { value: new THREE.Vector3(...part.color) } };
      if (part.image) {
        geometry.setAttribute("uv", new THREE.Float32BufferAttribute(part.uvs, 2));
        const size = Math.sqrt(part.image.length / 4);
        // Without mipmaps, which would mix each face with its neighbours on the image.
        const map = new THREE.DataTexture(part.image, size, size);
        map.magFilter = map.minFilter = THREE.LinearFilter;
        map.needsUpdate = true;
        uniforms.map = { value: map };
      }
      const material = new THREE.ShaderMaterial({
        uniforms,
        defines: part.image ? { PAINTED: "" } : {},
        vertexShader,
        fragmentShader,
        // Planes and open meshes must not vanish when seen from behind.
        side: THREE.DoubleSide,
        polygonOffset: true,
        polygonOffsetFactor: 1,
        polygonOffsetUnits: 1,
      });
      const mesh = new THREE.Mesh(geometry, material);
      mesh.name = part.name;
      mesh.userData.part = part;
      model.add(mesh);
    }
    pose();
    highlight();
  }

  /** Puts the gizmo where the selected part or bone is. */
  function place(at = selected) {
    hinge.position.set(0, 0, 0);
    hinge.quaternion.identity();
    const index = rig?.bones.findIndex((b) => b.name === rig!.selected) ?? -1;
    const handled = tool === "move" || tool === "turn" || tool === "size";
    if (rig ? index < 0 || !rig.posable : !selected || !handled) {
      gizmo.detach();
    } else if (rig) {
      const bone = rig.bones[index];
      hinge.position.copy(headOf(bone, index));
      hinge.quaternion.setFromRotationMatrix(matrixOf(bone.parent));
      proxy.position.set(0, 0, 0);
      const [x, y, z] = rig.rotation.map(THREE.MathUtils.degToRad);
      proxy.rotation.set(x, y, z);
      proxy.scale.set(1, 1, 1);
      gizmo.setMode("rotate");
      gizmo.attach(proxy);
    } else if (together.length > 1 && handled) {
      const bounds = new THREE.Box3();
      for (const mesh of model.children) {
        if (together.some((p) => p.name === mesh.name)) bounds.expandByObject(mesh);
      }
      bounds.getCenter(centre);
      proxy.position.copy(centre);
      proxy.rotation.set(0, 0, 0);
      proxy.scale.set(1, 1, 1);
      gizmo.setMode(({ move: "translate", turn: "rotate", size: "scale" } as const)[tool as "move"]);
      gizmo.attach(proxy);
    } else if (at && handled) {
      proxy.position.set(...at.position);
      const [x, y, z] = at.rotation.map(THREE.MathUtils.degToRad);
      proxy.rotation.set(x, y, z);
      proxy.scale.set(...at.scale);
      gizmo.setMode(({ move: "translate", turn: "rotate", size: "scale" } as const)[tool as "move"]);
      gizmo.attach(proxy);
    }
    draw();
  }

  function select(parts: Part[], chosen: number[], using: Tool) {
    together = parts;
    selected = parts.at(-1);
    faces = chosen;
    tool = using;
    unaim();
    unring();
    canvas.style.cursor = "";
    place();
    highlight();
  }

  function setRig(next: Rig | null) {
    rig = next;
    unaim();
    if (rig) unring();
    pose();
    skeleton();
    // A drag owns the gizmo until it ends; a cancelled one has no axis left.
    if (!gizmo.dragging || !gizmo.axis) place();
    highlight();
  }

  /** Keeps the gizmo on a part that something else is dragging. */
  function follow(part: Part | undefined) {
    if (!gizmo.dragging) place(part);
  }

  /** Forgets what a preview showed. */
  function restore(parts: Part[]) {
    show(parts);
    place();
  }

  const dragging = () => gizmo.dragging || !!pull || !!painting || !!box;

  function cancel() {
    if (box) {
      pressed = null;
      endBox(false);
    } else if (painting) {
      endPaint(false);
    } else if (pull) {
      pressed = null;
      endPull(false);
    } else if (gizmo.dragging) {
      // Without an axis the gizmo ignores the release that follows.
      turning = null;
      gizmo.detach();
      events.commit(null);
    }
  }

  /** Looks at the whole model from the front, its left and above. */
  /** Keys that move the camera while held, as steps to the right and forward. By `code`, for any keyboard language. */
  const WALK: Record<string, [number, number]> = { KeyW: [0, 1], KeyS: [0, -1], KeyA: [-1, 0], KeyD: [1, 0] };
  const held = new Set<string>();
  let walking = 0;

  function walk(before: number) {
    walking = requestAnimationFrame((now) => {
      const seconds = Math.min(now - before, 50) / 1000;
      // Along the floor, whichever way the camera tilts; farther out, faster.
      const right = new THREE.Vector3().setFromMatrixColumn(camera.matrix, 0);
      const forward = new THREE.Vector3().crossVectors(camera.up, right);
      const step = new THREE.Vector3();
      for (const code of held) step.addScaledVector(right, WALK[code][0]).addScaledVector(forward, WALK[code][1]);
      step.setLength(step.lengthSq() ? camera.position.distanceTo(controls.target) * seconds : 0);
      camera.position.add(step);
      controls.target.add(step);
      controls.update();
      unaim();
      unring();
      if (held.size) walk(now);
      else walking = 0;
    });
  }

  function keyDown(event: KeyboardEvent) {
    const typing = (event.target as HTMLElement).matches(
      "select, textarea, input:not([type=color], [type=checkbox], [type=range])",
    );
    // With Ctrl these are other commands, and a drag relies on the view it started in.
    if (!WALK[event.code] || typing || event.ctrlKey || event.metaKey || event.altKey || dragging()) return;
    held.add(event.code);
    if (!walking) walk(performance.now());
  }
  const keyUp = (event: KeyboardEvent) => held.delete(event.code);
  const letGo = () => held.clear();
  window.addEventListener("keydown", keyDown);
  window.addEventListener("keyup", keyUp);
  window.addEventListener("blur", letGo);

  function frame() {
    const bounds = new THREE.Box3().setFromObject(model);
    if (bounds.isEmpty()) bounds.set(new THREE.Vector3(-1, 0, -1), new THREE.Vector3(1, 1.6, 1));
    const sphere = bounds.getBoundingSphere(new THREE.Sphere());
    const half = THREE.MathUtils.degToRad(camera.fov / 2);
    const narrowest = Math.min(half, Math.atan(Math.tan(half) * camera.aspect));
    const distance = Math.max(sphere.radius, 0.1) / Math.sin(narrowest);
    controls.target.copy(sphere.center);
    camera.position
      .setFromSphericalCoords(distance, THREE.MathUtils.degToRad(70), THREE.MathUtils.degToRad(35))
      .add(sphere.center);
    controls.update();
    draw();
  }

  function dispose() {
    window.removeEventListener("keydown", keyDown);
    window.removeEventListener("keyup", keyUp);
    window.removeEventListener("blur", letGo);
    cancelAnimationFrame(walking);
    cancelAnimationFrame(pending);
    resize.disconnect();
    gizmo.dispose();
    controls.dispose();
    clear(model);
    clear(outline);
    clear(joints);
    unaim();
    unring();
    roundDot.dispose();
    renderer.dispose();
    canvas.remove();
  }

  return { show, select, mark, follow, setRig, restore, dragging, cancel, frame, dispose };
}
