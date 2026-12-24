import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import type { Command, Part, Vector } from "./document";

// The light of crates/render, so that the window looks like the images an AI gets.
const vertexShader = `
  varying vec3 facing;
  void main() {
    facing = normalMatrix * normal;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;
const fragmentShader = `
  uniform vec3 color;
  varying vec3 facing;
  void main() {
    vec3 n = normalize(facing);
    if (!gl_FrontFacing) n = -n;
    float shade = 0.35 + 0.65 * (0.5 + 0.5 * dot(n, vec3(-0.398, 0.597, 0.697)));
    gl_FragColor = vec4(color * shade, 1.0);
  }
`;

const ACCENT = "#d0902f";

export type Tool = "move" | "turn" | "size" | "pull";

export type Events = {
  pick: (part: string | null, face: number | null, add: boolean) => void;
  /** How far `face` moves when `faces` are pulled out by 1, or null if they cannot be. */
  pullAxis: (part: string, faces: number[], face: number) => Promise<Vector | null>;
  /** A drag is under way and would do this. */
  preview: (commands: Command[]) => void;
  /** A drag ended; null means that nothing changed. */
  commit: (commands: Command[] | null) => void;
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
  scene.add(model, outline);

  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
  const controls = new OrbitControls(camera, canvas);

  // The gizmo drags a stand-in, because the meshes are replaced while it is dragged.
  const proxy = new THREE.Object3D();
  // ochre-core turns about X, then Y, then Z.
  proxy.rotation.order = "ZYX";
  scene.add(proxy);
  const gizmo = new TransformControls(camera, canvas);
  gizmo.setTranslationSnap(0.01);
  gizmo.setRotationSnap(THREE.MathUtils.degToRad(5));
  gizmo.setScaleSnap(0.05);
  scene.add(gizmo.getHelper());

  let selected: Part | undefined;
  let faces: number[] = [];
  let tool: Tool = "move";
  let turning: Command[] | null = null;
  let pull: Pull | null = null;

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

  gizmo.addEventListener("dragging-changed", (event) => (controls.enabled = !event.value));
  gizmo.addEventListener("objectChange", () => {
    turning = moved();
    // Back at the start there is nothing to apply, but the last preview must still go.
    events.preview(turning ?? []);
  });
  gizmo.addEventListener("mouseUp", () => {
    events.commit(turning);
    turning = null;
  });

  function rayAt(event: PointerEvent) {
    const box = canvas.getBoundingClientRect();
    const at = new THREE.Vector2(
      ((event.clientX - box.left) / box.width) * 2 - 1,
      1 - ((event.clientY - box.top) / box.height) * 2,
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(at, camera);
    return ray;
  }

  function hitAt(event: PointerEvent) {
    const hit = rayAt(event).intersectObjects(model.children)[0];
    if (!hit) return null;
    return { part: hit.object.name, face: hit.object.userData.faces[hit.faceIndex!] as number, point: hit.point };
  }

  function selectedFaceAt(event: PointerEvent) {
    if (tool !== "pull" || !selected) return null;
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

  // Before OrbitControls, so that a press on a selected face does not turn the view.
  canvas.addEventListener(
    "pointerdown",
    (event) => {
      (document.activeElement as HTMLElement | null)?.blur();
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
  canvas.addEventListener("pointerdown", (event) => (pressed = { event, onGizmo: gizmo.axis !== null }));
  canvas.addEventListener("pointermove", (event) => {
    if (pull) {
      pull.latest = event;
      drag();
    } else {
      canvas.style.cursor = !event.buttons && selectedFaceAt(event) ? "grab" : "";
    }
  });
  canvas.addEventListener("pointercancel", () => endPull(false));
  canvas.addEventListener("pointerup", (event) => {
    const start = pressed;
    pressed = null;
    const dragged = !!pull?.distance;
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
    const hit = hitAt(event);
    events.pick(hit?.part ?? null, hit?.face ?? null, event.shiftKey);
  });

  function clear(group: THREE.Group) {
    for (const child of group.children as THREE.Mesh<THREE.BufferGeometry, THREE.Material>[]) {
      child.geometry.dispose();
      child.material.dispose();
    }
    group.clear();
  }

  function highlight() {
    clear(outline);
    const mesh = model.children.find((child) => child.name === selected?.name) as THREE.Mesh | undefined;
    if (mesh) {
      // The faint second pass shows a part that others hide.
      for (const [opacity, depthTest] of [[1, true], [0.3, false]] as const) {
        const material = new THREE.LineBasicMaterial({ color: ACCENT, transparent: true, opacity, depthTest });
        outline.add(new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry, 1), material));
      }
      const chosen: number[] = [];
      const positions = mesh.geometry.getAttribute("position").array;
      (mesh.userData.faces as number[]).forEach((face, triangle) => {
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

  function show(parts: Part[]) {
    clear(model);
    for (const part of parts) {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", new THREE.Float32BufferAttribute(part.positions, 3));
      geometry.setAttribute("normal", new THREE.Float32BufferAttribute(part.normals, 3));
      const material = new THREE.ShaderMaterial({
        uniforms: { color: { value: new THREE.Vector3(...part.color) } },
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
      mesh.userData.faces = part.faces;
      model.add(mesh);
    }
    highlight();
  }

  /** Puts the gizmo where the selected part is. */
  function place() {
    if (!selected || tool === "pull") {
      gizmo.detach();
    } else {
      proxy.position.set(...selected.position);
      const [x, y, z] = selected.rotation.map(THREE.MathUtils.degToRad);
      proxy.rotation.set(x, y, z);
      proxy.scale.set(...selected.scale);
      gizmo.setMode(({ move: "translate", turn: "rotate", size: "scale" } as const)[tool]);
      gizmo.attach(proxy);
    }
    draw();
  }

  function select(part: Part | undefined, chosen: number[], using: Tool) {
    selected = part;
    faces = chosen;
    tool = using;
    place();
    highlight();
  }

  /** Forgets what a preview showed. */
  function restore(parts: Part[]) {
    show(parts);
    place();
  }

  const dragging = () => gizmo.dragging || !!pull;

  function cancel() {
    if (pull) {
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
    cancelAnimationFrame(pending);
    resize.disconnect();
    gizmo.dispose();
    controls.dispose();
    clear(model);
    clear(outline);
    renderer.dispose();
    canvas.remove();
  }

  return { show, select, restore, dragging, cancel, frame, dispose };
}
