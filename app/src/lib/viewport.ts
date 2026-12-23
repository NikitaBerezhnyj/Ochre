import * as THREE from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import type { Part } from "./document";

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

export function createViewport(container: HTMLElement, pick: (name: string | null) => void) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(window.devicePixelRatio);
  container.append(renderer.domElement);

  const scene = new THREE.Scene();
  scene.add(new THREE.GridHelper(10, 20, "#6b6252", "#353027"));
  const model = new THREE.Group();
  const outline = new THREE.Group();
  scene.add(model, outline);

  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
  const controls = new OrbitControls(camera, renderer.domElement);

  let pending = 0;
  const draw = () => {
    pending ||= requestAnimationFrame(() => {
      pending = 0;
      renderer.render(scene, camera);
    });
  };
  controls.addEventListener("change", draw);

  const resize = new ResizeObserver(() => {
    const { clientWidth: width, clientHeight: height } = container;
    renderer.setSize(width, height);
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
    draw();
  });
  resize.observe(container);

  let pressed: PointerEvent | null = null;
  renderer.domElement.addEventListener("pointerdown", (event) => (pressed = event));
  renderer.domElement.addEventListener("pointerup", (event) => {
    const start = pressed;
    pressed = null;
    // A press that moved was turning the view, not choosing a part.
    if (start?.button !== 0 || Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY) > 4) {
      return;
    }
    const box = renderer.domElement.getBoundingClientRect();
    const at = new THREE.Vector2(
      ((event.clientX - box.left) / box.width) * 2 - 1,
      1 - ((event.clientY - box.top) / box.height) * 2,
    );
    const ray = new THREE.Raycaster();
    ray.setFromCamera(at, camera);
    pick(ray.intersectObjects(model.children)[0]?.object.name ?? null);
  });

  function clear(group: THREE.Group) {
    for (const child of group.children as THREE.Mesh<THREE.BufferGeometry, THREE.Material>[]) {
      child.geometry.dispose();
      child.material.dispose();
    }
    group.clear();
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
      model.add(mesh);
    }
    draw();
  }

  function select(name: string | null) {
    clear(outline);
    const mesh = model.children.find((child) => child.name === name) as THREE.Mesh | undefined;
    if (mesh) {
      // The faint second pass shows a part that others hide.
      for (const [opacity, depthTest] of [[1, true], [0.3, false]] as const) {
        const material = new THREE.LineBasicMaterial({ color: ACCENT, transparent: true, opacity, depthTest });
        outline.add(new THREE.LineSegments(new THREE.EdgesGeometry(mesh.geometry), material));
      }
    }
    draw();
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
    controls.dispose();
    clear(model);
    clear(outline);
    renderer.dispose();
    renderer.domElement.remove();
  }

  return { show, select, frame, dispose };
}
