import type { Command, Document, Part, Vector } from "./document";

type Shape = {
  label: string;
  tip: string;
  command: string;
  /** How far the shape reaches from its middle, across and up. */
  half: [number, number];
  sizes: Record<string, unknown>;
};

export const shapes: Shape[] = [
  { label: "Box", tip: "Add a box", command: "add_box", half: [0.2, 0.2], sizes: { size: [0.4, 0.4, 0.4] } },
  { label: "Ball", tip: "Add a ball (sphere)", command: "add_sphere", half: [0.2, 0.2], sizes: { radius: 0.2, segments: 12, rings: 8 } },
  { label: "Tube", tip: "Add a tube with flat ends (cylinder)", command: "add_cylinder", half: [0.12, 0.25], sizes: { radius: 0.12, height: 0.5, segments: 12 } },
  { label: "Capsule", tip: "Add a tube with round ends, good for arms and legs", command: "add_capsule", half: [0.12, 0.25], sizes: { radius: 0.12, height: 0.5, segments: 12, rings: 3 } },
  { label: "Cone", tip: "Add a cone with the point up", command: "add_cone", half: [0.2, 0.2], sizes: { radius: 0.2, height: 0.4, segments: 12 } },
  { label: "Plane", tip: "Add a flat square", command: "add_plane", half: [0.3, 0], sizes: { size: [0.6, 0.6] } },
];

/** The names of the groups, in the order of their first parts. */
export const groupsOf = (parts: Part[]) => [...new Set(parts.flatMap((p) => p.group ?? []))];

export function freeName(wanted: string, taken: { name: string }[]) {
  const names = new Set(taken.map((t) => t.name));
  if (!names.has(wanted)) return wanted;
  const stem = wanted.replace(/ \d+$/, "");
  let n = 2;
  while (names.has(`${stem} ${n}`)) n++;
  return `${stem} ${n}`;
}

/** The least and greatest X of everything the parts reach. */
function across(parts: Part[]): [number, number] {
  let least = Infinity;
  let most = -Infinity;
  for (const part of parts) {
    for (let i = 0; i < part.positions.length; i += 3) {
      least = Math.min(least, part.positions[i]);
      most = Math.max(most, part.positions[i]);
    }
  }
  return [least, most];
}

/** Puts a new shape on the floor, beside what is already there. */
export function addShape(document: Document, shape: Shape, selected: Part | undefined) {
  const name = freeName(shape.label, document.parts);
  const [width, height] = shape.half;
  const x = document.parts.length ? across(document.parts)[1] + width + 0.05 : 0;
  const commands: Command[] = [];
  let material = selected?.material ?? document.materials[0]?.name;
  if (!material) {
    material = "Colour 1";
    commands.push({ type: "add_material", name: material, color: [0.72, 0.68, 0.6] });
  }
  const position: Vector = [+x.toFixed(3), height, 0];
  commands.push({ type: shape.command, name, material, position, ...shape.sizes });
  return { name, commands };
}

/** Copies the parts beside themselves, keeping how they stand to each other. */
export function duplicateParts(document: Document, parts: Part[]) {
  const [least, most] = across(parts);
  const taken: { name: string }[] = [...document.parts];
  const commands: Command[] = [];
  const names = parts.map((part) => {
    const name = freeName(part.name, taken);
    taken.push({ name });
    const [x, y, z] = part.position;
    commands.push(
      { type: "duplicate_part", name: part.name, new_name: name },
      { type: "set_part_transform", name, position: [+(x + most - least + 0.05).toFixed(3), y, z] },
    );
    return name;
  });
  const groups = groupsOf(document.parts).map((name) => ({ name }));
  for (const { name: group } of [...groups]) {
    if (document.parts.some((p) => p.group === group && !parts.includes(p))) continue;
    const copy = freeName(group, groups);
    groups.push({ name: copy });
    parts.forEach((part, i) => {
      if (part.group === group) commands.push({ type: "set_part_group", name: names[i], group: copy });
    });
  }
  return { names, commands };
}
