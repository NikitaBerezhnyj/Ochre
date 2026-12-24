//! Binary glTF 2.0, whose axes and units are the model's own.

use std::collections::HashMap;

use ochre_core::{Clip, Error, Material, Part, Project, Surface, Texture};
use serde_json::{Map, Value, json};

use crate::{Layout, free, joint, layout, linear, material_index, png, rest, tangent, times};

const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const LINEAR: u32 = 9729;
const CLAMP_TO_EDGE: u32 = 33071;

/// Parts bound to bones become one skinned mesh; every other part is a static mesh of its
/// own. The project must be valid.
pub fn glb(project: &Project) -> Result<Vec<u8>, Error> {
    let surfaces = crate::surfaces(project)?;
    let mut buffer = Buffer::default();
    let mut nodes: Vec<Value> = project
        .skeleton
        .iter()
        .map(|bone| json!({"name": bone.name, "translation": rest(project, &bone.name)}))
        .collect();
    let mut roots = Vec::new();
    for (index, bone) in project.skeleton.iter().enumerate() {
        match &bone.parent {
            Some(parent) => push(&mut nodes[joint(project, parent)], "children", index),
            None => roots.push(index),
        }
    }

    let mut scene = Vec::new();
    let mut meshes = Vec::new();
    let mut skins = Vec::new();
    if !roots.is_empty() {
        // The joints of a skin need one common root.
        scene.push(nodes.len());
        nodes.push(json!({"name": free(project, "Armature"), "children": roots}));
        let inverse: Vec<f32> = project
            .skeleton
            .iter()
            .flat_map(|bone| {
                let [x, y, z] = bone.head;
                [
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -x, -y, -z, 1.0,
                ]
            })
            .collect();
        let inverse = buffer.floats("MAT4", 16, &inverse, false);
        let joints: Vec<usize> = (0..project.skeleton.len()).collect();
        skins.push(json!({"joints": joints, "inverseBindMatrices": inverse}));
    }

    let textures = project.textures();
    let Layout {
        painted,
        meshes: groups,
    } = layout(project, &surfaces, &textures);
    for group in groups {
        let primitives: Vec<Value> = (0..project.materials.len() + painted.len())
            .filter_map(|material| {
                let faces: Vec<_> = group
                    .faces
                    .iter()
                    .filter(|f| f.0 == material)
                    .copied()
                    .collect();
                (!faces.is_empty()).then(|| buffer.primitive(project, &textures, material, &faces))
            })
            .collect();
        let mut node = json!({"name": free(project, group.name), "mesh": meshes.len()});
        if group.skinned {
            node["skin"] = 0.into();
        }
        scene.push(nodes.len());
        nodes.push(node);
        meshes.push(json!({"name": group.name, "primitives": primitives}));
    }

    let mut materials: Vec<Value> = project
        .materials
        .iter()
        .map(|m| {
            let [r, g, b] = m.color.map(linear);
            material(m, &m.name, json!({"baseColorFactor": [r, g, b, 1.0]}))
        })
        .collect();
    // The texture already has the material's colour under the paint.
    materials.extend(painted.iter().enumerate().map(|(texture, part)| {
        let m = &project.materials[material_index(project, &part.material)];
        let name = format!("{} ({})", m.name, part.name);
        material(m, &name, json!({"baseColorTexture": {"index": texture}}))
    }));
    let animations: Vec<Value> = if project.skeleton.is_empty() {
        Vec::new()
    } else {
        let clips = project.clips.iter();
        clips.map(|clip| buffer.animation(project, clip)).collect()
    };
    // Last, as every accessor before has the buffer view of its own index.
    let images: Vec<Value> = painted
        .iter()
        .map(|part| buffer.image(&textures[part.name.as_str()]))
        .collect();
    let samplers: Vec<Value> = painted
        .first()
        .map(|_| {
            json!({"magFilter": LINEAR, "minFilter": LINEAR,
                   "wrapS": CLAMP_TO_EDGE, "wrapT": CLAMP_TO_EDGE})
        })
        .into_iter()
        .collect();
    let sources: Vec<Value> = (0..painted.len())
        .map(|image| json!({"source": image, "sampler": 0}))
        .collect();

    let mut document = Map::new();
    document.insert(
        "asset".into(),
        json!({"version": "2.0", "generator": "Ochre"}),
    );
    document.insert("scene".into(), json!(0));
    document.insert("scenes".into(), json!([{"nodes": scene}]));
    document.insert(
        "buffers".into(),
        json!([{"byteLength": buffer.bytes.len()}]),
    );
    // glTF does not allow empty arrays.
    for (name, values) in [
        ("nodes", nodes),
        ("meshes", meshes),
        ("materials", materials),
        ("textures", sources),
        ("images", images),
        ("samplers", samplers),
        ("skins", skins),
        ("animations", animations),
        ("accessors", buffer.accessors),
        ("bufferViews", buffer.views),
    ] {
        if !values.is_empty() {
            document.insert(name.into(), values.into());
        }
    }
    Ok(container(Value::Object(document), buffer.bytes))
}

/// The finish of `m` under the given base colour.
fn material(m: &Material, name: &str, mut base: Value) -> Value {
    base["roughnessFactor"] = m.roughness.into();
    base["metallicFactor"] = m.metallic.into();
    json!({"name": name, "doubleSided": true, "pbrMetallicRoughness": base})
}

fn push(node: &mut Value, key: &str, child: usize) {
    let list = &mut node[key];
    if list.is_null() {
        *list = json!([]);
    }
    list.as_array_mut().expect("a list").push(child.into());
}

/// The quaternion (x, y, z, w) of turns about X, then Y, then Z, in degrees.
fn quaternion(degrees: [f32; 3]) -> [f32; 4] {
    let [(sx, cx), (sy, cy), (sz, cz)] = degrees.map(|d| (d.to_radians() / 2.0).sin_cos());
    [
        sx * cy * cz - cx * sy * sz,
        cx * sy * cz + sx * cy * sz,
        cx * cy * sz - sx * sy * cz,
        cx * cy * cz + sx * sy * sz,
    ]
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    /// Returns the index of the new accessor.
    fn accessor(
        &mut self,
        kind: &str,
        component: u32,
        count: usize,
        target: Option<u32>,
        data: impl IntoIterator<Item = u8>,
    ) -> usize {
        // Every accessor starts on a multiple of its component size.
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        let offset = self.bytes.len();
        self.bytes.extend(data);
        let mut view = json!({
            "buffer": 0,
            "byteOffset": offset,
            "byteLength": self.bytes.len() - offset,
        });
        if let Some(target) = target {
            view["target"] = target.into();
        }
        self.accessors.push(json!({
            "bufferView": self.views.len(),
            "componentType": component,
            "count": count,
            "type": kind,
        }));
        self.views.push(view);
        self.accessors.len() - 1
    }

    /// `bounds` adds the smallest and largest values, which some accessors must state.
    fn floats(&mut self, kind: &str, width: usize, values: &[f32], bounds: bool) -> usize {
        let data = values.iter().flat_map(|v| v.to_le_bytes());
        let index = self.accessor(kind, FLOAT, values.len() / width, None, data);
        if bounds {
            let ends = |pick: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..width)
                    .map(|a| values.iter().skip(a).step_by(width).copied().reduce(pick))
                    .map(|v| v.expect("an accessor is never empty"))
                    .collect()
            };
            self.accessors[index]["min"] = ends(f32::min).into();
            self.accessors[index]["max"] = ends(f32::max).into();
        }
        index
    }

    /// Faces of one material. Corners are not shared between faces, so that each has the
    /// normal of its own face where an edge is sharp.
    fn primitive(
        &mut self,
        project: &Project,
        textures: &HashMap<&str, Texture>,
        material: usize,
        faces: &[(usize, &Part, &Surface)],
    ) -> Value {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut tangents = Vec::new();
        let mut uvs = Vec::new();
        let mut joints = Vec::new();
        let mut weights = Vec::new();
        let mut indices = Vec::new();
        for &(_, part, surface) in faces {
            let first = (positions.len() / 3) as u32;
            for (point, normal) in surface.points.iter().zip(&surface.normals) {
                positions.extend(point);
                normals.extend(normal);
                tangents.extend(tangent(*normal));
            }
            if let Some(texture) = textures.get(surface.part) {
                uvs.extend(texture.uvs(surface.face).iter().flatten());
            }
            for &vertex in &surface.vertices {
                if let Some((four, share)) = project.vertex_skin(part, vertex) {
                    joints.push(four);
                    weights.extend(share);
                }
            }
            let corners = surface.triangles.iter().flatten();
            indices.extend(corners.map(|&c| first + c as u32));
        }
        let count = positions.len() / 3;
        let mut attributes = json!({
            "POSITION": self.floats("VEC3", 3, &positions, true),
            "NORMAL": self.floats("VEC3", 3, &normals, false),
            "TANGENT": self.floats("VEC4", 4, &tangents, false),
        });
        if !uvs.is_empty() {
            attributes["TEXCOORD_0"] = self.floats("VEC2", 2, &uvs, false).into();
        }
        if !joints.is_empty() {
            let data = joints.iter().flatten().flat_map(|j| j.to_le_bytes());
            attributes["JOINTS_0"] = self
                .accessor("VEC4", UNSIGNED_SHORT, count, None, data)
                .into();
            attributes["WEIGHTS_0"] = self.floats("VEC4", 4, &weights, false).into();
        }
        for accessor in attributes.as_object().expect("an object").values() {
            // Each accessor has a view of its own, at the same index.
            let index = accessor.as_u64().expect("an index") as usize;
            self.views[index]["target"] = ARRAY_BUFFER.into();
        }
        let data = indices.iter().flat_map(|i| i.to_le_bytes());
        let indices = self.accessor(
            "SCALAR",
            UNSIGNED_INT,
            indices.len(),
            Some(ELEMENT_ARRAY_BUFFER),
            data,
        );
        json!({"attributes": attributes, "indices": indices, "material": material})
    }

    fn image(&mut self, texture: &Texture) -> Value {
        let data = png(texture);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": data.len(),
        }));
        self.bytes.extend(data);
        json!({"bufferView": self.views.len() - 1, "mimeType": "image/png"})
    }

    /// Every bone is keyed: a clip then states a whole pose, and is never left without the
    /// channels glTF requires.
    fn animation(&mut self, project: &Project, clip: &Clip) -> Value {
        let times = times(clip.length);
        let poses: Vec<_> = times.iter().map(|&t| clip.pose_at(t)).collect();
        let input = self.floats("SCALAR", 1, &times, true);
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        for (node, bone) in project.skeleton.iter().enumerate() {
            let rest = rest(project, &bone.name);
            let mut translations = Vec::new();
            let mut rotations = Vec::new();
            let mut previous = [0.0, 0.0, 0.0, 1.0f32];
            for pose in &poses {
                let pose = pose.get(&bone.name).copied().unwrap_or_default();
                translations.extend((0..3).map(|a| rest[a] + pose.translation[a]));
                let mut q = quaternion(pose.rotation);
                // The same turn has two quaternions; keep to the one nearer the last.
                if (0..4).map(|i| q[i] * previous[i]).sum::<f32>() < 0.0 {
                    q = q.map(|c| -c);
                }
                previous = q;
                rotations.extend(q);
            }
            for (path, kind, width, values) in [
                ("translation", "VEC3", 3, translations),
                ("rotation", "VEC4", 4, rotations),
            ] {
                let output = self.floats(kind, width, &values, false);
                channels.push(json!({
                    "sampler": samplers.len(),
                    "target": {"node": node, "path": path},
                }));
                samplers.push(json!({"input": input, "output": output}));
            }
        }
        json!({"name": clip.name, "samplers": samplers, "channels": channels})
    }
}

/// The header, then the JSON and binary chunks, each padded to 4 bytes.
fn container(document: Value, mut binary: Vec<u8>) -> Vec<u8> {
    let mut json = document.to_string().into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    binary.resize(binary.len().next_multiple_of(4), 0);
    let length = 12 + 8 + json.len() + 8 + binary.len();
    let mut file = Vec::with_capacity(length);
    file.extend(b"glTF");
    file.extend(2u32.to_le_bytes());
    file.extend((length as u32).to_le_bytes());
    for (kind, chunk) in [(b"JSON", json), (b"BIN\0", binary)] {
        file.extend((chunk.len() as u32).to_le_bytes());
        file.extend(kind);
        file.extend(chunk);
    }
    file
}
