//! Binary FBX 7.4, Y up as the model is, but in centimetres, the unit FBX counts in.

use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

use fbxcel::low::FbxVersion;
use fbxcel::writer::v7400::binary::{FbxFooter, Result as Written, Writer};
use ochre_core::{Clip, Error, Part, Project, Texture};

use crate::{Layout, Mesh, free, joint, layout, linear, material_index, png, rest, tangent, times};

/// Centimetres in a metre.
const SCALE: f32 = 100.0;
/// What FBX counts time in.
const TICKS_PER_SECOND: f64 = 46_186_158_000.0;
// Autodesk's reader, which Unity uses, calls a file corrupted unless these three agree.
// The values are the ones Blender's exporter writes.
const CREATION_TIME: &str = "1970-01-01 10:00:00:000";
const FILE_ID: [u8; 16] = [
    0x28, 0xb3, 0x2a, 0xeb, 0xb6, 0x24, 0xcc, 0xc2, 0xbf, 0xc8, 0xb0, 0x2a, 0xa9, 0x2b, 0xfc, 0xf1,
];
const FOOTER_ID: [u8; 16] = [
    0xfa, 0xbc, 0xab, 0x09, 0xd0, 0xc8, 0xd4, 0x66, 0xb1, 0x76, 0xfb, 0x83, 0x1c, 0xf7, 0x26, 0x7e,
];
/// The id connections give the top of the scene.
const ROOT: i64 = 0;

/// `model` is the name of the file, which the images inside are named after.
pub fn fbx(project: &Project, model: &str) -> Result<Vec<u8>, Error> {
    let surfaces = crate::surfaces(project)?;
    let textures = project.textures();
    let layout = layout(project, &surfaces, &textures);
    let mut scene = Scene::default();
    let bones = scene.skeleton(project);
    scene.meshes(project, model, &layout, &textures, &bones);
    let takes: Vec<Node> = if project.skeleton.is_empty() {
        Vec::new()
    } else {
        let clips = project.clips.iter();
        clips
            .map(|clip| scene.animation(project, clip, &bones))
            .collect()
    };
    Ok(write(&scene.document(takes)).expect("memory can be written"))
}

enum Value {
    Bool(bool),
    I32(i32),
    I64(i64),
    F64(f64),
    Text(String),
    Bytes(Vec<u8>),
    I32s(Vec<i32>),
    I64s(Vec<i64>),
    F32s(Vec<f32>),
    F64s(Vec<f64>),
}

macro_rules! value_from {
    ($($from:ty => $variant:ident),*) => {$(
        impl From<$from> for Value {
            fn from(value: $from) -> Self {
                Self::$variant(value.into())
            }
        }
    )*};
}
value_from!(bool => Bool, i32 => I32, i64 => I64, f64 => F64, &str => Text, String => Text,
    Vec<u8> => Bytes, Vec<i32> => I32s, Vec<i64> => I64s, Vec<f32> => F32s, Vec<f64> => F64s);

/// A record of the file: a name, its values and the records inside it.
struct Node {
    name: &'static str,
    values: Vec<Value>,
    children: Vec<Node>,
}

impl Node {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            values: Vec::new(),
            children: Vec::new(),
        }
    }

    fn with(mut self, value: impl Into<Value>) -> Self {
        self.values.push(value.into());
        self
    }

    fn holding(mut self, children: impl IntoIterator<Item = Node>) -> Self {
        self.children.extend(children);
        self
    }
}

fn leaf(name: &'static str, value: impl Into<Value>) -> Node {
    Node::new(name).with(value)
}

/// One entry of a `Properties70` record.
fn property(
    name: &str,
    kind: &str,
    label: &str,
    flags: &str,
    values: impl IntoIterator<Item = Value>,
) -> Node {
    let mut node = Node::new("P").with(name).with(kind).with(label).with(flags);
    node.values.extend(values);
    node
}

fn integer(name: &str, value: i32) -> Node {
    property(name, "int", "Integer", "", [value.into()])
}

fn choice(name: &str, value: i32) -> Node {
    property(name, "enum", "", "", [value.into()])
}

fn number(name: &str, value: f64) -> Node {
    property(name, "double", "Number", "", [value.into()])
}

fn time(name: &str, seconds: f32) -> Node {
    property(name, "KTime", "Time", "", [ticks(seconds).into()])
}

fn vector(name: &str, kind: &str, value: [f32; 3]) -> Node {
    let values = value.map(|v| f64::from(v).into());
    property(name, kind, "", "A", values)
}

fn properties(entries: impl IntoIterator<Item = Node>) -> Node {
    Node::new("Properties70").holding(entries)
}

fn ticks(seconds: f32) -> i64 {
    (f64::from(seconds) * TICKS_PER_SECOND).round() as i64
}

fn doubles(values: impl IntoIterator<Item = f32>) -> Vec<f64> {
    values.into_iter().map(f64::from).collect()
}

/// A column-major matrix that only moves, to `at` in metres.
fn translation(at: [f32; 3]) -> Vec<f64> {
    let [x, y, z] = at.map(|c| c * SCALE);
    doubles([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
    ])
}

/// The ids of a bone's model and of the cluster that skins to it.
struct Joint {
    model: i64,
    cluster: i64,
}

#[derive(Default)]
struct Scene {
    last_id: i64,
    objects: Vec<Node>,
    connections: Vec<Node>,
}

impl Scene {
    fn id(&mut self) -> i64 {
        self.last_id += 1;
        // Some readers take small numbers for the ids they give out themselves.
        1_000_000 + self.last_id
    }

    /// Adds an object. `class` follows the name, `subclass` says which of its class it is.
    fn object(
        &mut self,
        kind: &'static str,
        name: &str,
        class: &str,
        subclass: &str,
        children: impl IntoIterator<Item = Node>,
    ) -> i64 {
        let id = self.id();
        let node = Node::new(kind)
            .with(id)
            .with(format!("{name}\0\u{1}{class}"))
            .with(subclass)
            .holding(children);
        self.objects.push(node);
        id
    }

    fn connect(&mut self, child: i64, parent: i64) {
        let node = Node::new("C").with("OO").with(child).with(parent);
        self.connections.push(node);
    }

    fn connect_to(&mut self, child: i64, parent: i64, property: &str) {
        let node = Node::new("C").with("OP").with(child).with(parent);
        self.connections.push(node.with(property));
    }

    /// A node of the scene, `at` metres from its parent.
    fn model(&mut self, name: &str, subclass: &str, at: [f32; 3]) -> i64 {
        let at = at.map(|c| c * SCALE);
        self.object(
            "Model",
            name,
            "Model",
            subclass,
            [
                leaf("Version", 232),
                properties([
                    choice("InheritType", 1),
                    vector("Lcl Translation", "Lcl Translation", at),
                ]),
                leaf("Shading", true),
                leaf("Culling", "CullingOff"),
            ],
        )
    }

    /// The bones under one node of their own, in the order of the skeleton.
    fn skeleton(&mut self, project: &Project) -> Vec<Joint> {
        if project.skeleton.is_empty() {
            return Vec::new();
        }
        let armature = self.model(&free(project, "Armature"), "Null", [0.0; 3]);
        self.connect(armature, ROOT);
        self.attribute(armature, "Null", "Null");
        let joints: Vec<Joint> = project
            .skeleton
            .iter()
            .map(|bone| {
                let at = rest(project, &bone.name);
                let model = self.model(&bone.name, "LimbNode", at);
                self.attribute(model, "LimbNode", "Skeleton");
                Joint {
                    model,
                    cluster: self.id(),
                }
            })
            .collect();
        // A bone may come before its parent, so they are connected once all have ids.
        for (bone, this) in project.skeleton.iter().zip(&joints) {
            let parent = bone.parent.as_ref();
            let parent = parent.map_or(armature, |p| joints[joint(project, p)].model);
            self.connect(this.model, parent);
        }
        joints
    }

    fn attribute(&mut self, model: i64, subclass: &str, flag: &str) {
        let flags = [leaf("TypeFlags", flag)];
        let id = self.object("NodeAttribute", "", "NodeAttribute", subclass, flags);
        self.connect(id, model);
    }

    fn meshes(
        &mut self,
        project: &Project,
        file: &str,
        layout: &Layout,
        textures: &HashMap<&str, Texture>,
        bones: &[Joint],
    ) {
        let mut materials = vec![None; project.materials.len() + layout.painted.len()];
        for mesh in &layout.meshes {
            let name = free(project, mesh.name);
            let model = self.model(&name, "Mesh", [0.0; 3]);
            self.connect(model, ROOT);
            // The materials of this mesh, which its faces number from 0.
            let mut used: Vec<usize> = mesh.faces.iter().map(|f| f.0).collect();
            used.sort_unstable();
            used.dedup();
            for &index in &used {
                let id = *materials[index].get_or_insert_with(|| {
                    self.material(project, file, &layout.painted, textures, index)
                });
                self.connect(id, model);
            }
            let geometry = self.object(
                "Geometry",
                &name,
                "Geometry",
                "Mesh",
                geometry(textures, mesh, &used),
            );
            self.connect(geometry, model);
            if mesh.skinned {
                self.skin(project, mesh, geometry, &name, model, bones);
            }
        }
    }

    fn material(
        &mut self,
        project: &Project,
        file: &str,
        painted: &[&Part],
        textures: &HashMap<&str, Texture>,
        index: usize,
    ) -> i64 {
        let texture = index.checked_sub(project.materials.len());
        let part = texture.map(|t| painted[t]);
        let m = match part {
            Some(part) => &project.materials[material_index(project, &part.material)],
            None => &project.materials[index],
        };
        let name = part.map_or_else(|| m.name.clone(), |p| format!("{} ({})", m.name, p.name));
        // The texture already has the material's colour under the paint.
        let color = if part.is_some() { [1.0; 3] } else { m.color };
        // The inverse of how a reader turns the shininess of this older kind of material
        // into roughness.
        let shininess = f64::from((1.0 - m.roughness) * 10.0).powi(2);
        let id = self.object(
            "Material",
            &name,
            "Material",
            "",
            [
                leaf("Version", 102),
                // Unity reads DiffuseColor as sRGB, Godot's reader takes any colour of an
                // FBX for linear. The latter looks for the values of this 3ds Max kind of
                // material first, but only when the shading model is not a standard one.
                leaf("ShadingModel", "unknown"),
                leaf("MultiLayer", 0),
                properties([
                    vector("DiffuseColor", "Color", color),
                    number("DiffuseFactor", 1.0),
                    number("Shininess", shininess),
                    number("ShininessExponent", shininess),
                    number("ReflectionFactor", m.metallic.into()),
                    number("Opacity", 1.0),
                    integer("3dsMax|ClassIDa", 0x3842_0192),
                    integer("3dsMax|ClassIDb", 0x45fe_4e1b),
                    vector("3dsMax|main|baseColor", "Color", color.map(linear)),
                    number("3dsMax|main|roughness", m.roughness.into()),
                    number("3dsMax|main|metalness", m.metallic.into()),
                ]),
            ],
        );
        if let Some(part) = part {
            let name = format!("{file}_{}_{index}", part.name);
            self.texture(id, &name, &textures[part.name.as_str()]);
        }
        id
    }

    /// The image goes inside the file. Importers unpack it into a folder that several models
    /// may share, so its name tells the model too and is one any file system takes.
    fn texture(&mut self, material: i64, name: &str, texture: &Texture) {
        let safe = |c: char| if c.is_alphanumeric() { c } else { '_' };
        let name: String = name.chars().map(safe).collect();
        let file = format!("{name}.png");
        let video = self.object(
            "Video",
            &file,
            "Video",
            "Clip",
            [
                leaf("Type", "Clip"),
                properties([property(
                    "Path",
                    "KString",
                    "XRefUrl",
                    "",
                    [file.as_str().into()],
                )]),
                leaf("UseMipMap", 0),
                leaf("Filename", file.as_str()),
                leaf("RelativeFilename", file.as_str()),
                leaf("Content", png(texture)),
            ],
        );
        let map = self.object(
            "Texture",
            &file,
            "Texture",
            "",
            [
                leaf("Type", "TextureVideoClip"),
                leaf("Version", 202),
                leaf("TextureName", format!("{file}\0\u{1}Texture")),
                leaf("Media", format!("{file}\0\u{1}Video")),
                leaf("FileName", file.as_str()),
                leaf("RelativeFilename", file.as_str()),
            ],
        );
        self.connect(video, map);
        self.connect_to(map, material, "DiffuseColor");
        self.connect_to(map, material, "3dsMax|main|baseColorMap");
    }

    /// Every bone has a cluster, even one that moves nothing, so that readers take it for a
    /// bone; the bind pose says where all of them stood.
    fn skin(
        &mut self,
        project: &Project,
        mesh: &Mesh,
        geometry: i64,
        name: &str,
        model: i64,
        bones: &[Joint],
    ) {
        let mut moved: Vec<(Vec<i32>, Vec<f64>)> = vec![Default::default(); bones.len()];
        let mut point = 0;
        for &(_, part, surface) in &mesh.faces {
            for &vertex in &surface.vertices {
                if let Some((four, shares)) = project.vertex_skin(part, vertex) {
                    for (bone, share) in four.into_iter().zip(shares) {
                        if share > 0.0 {
                            let (points, weights) = &mut moved[usize::from(bone)];
                            points.push(point);
                            weights.push(share.into());
                        }
                    }
                }
                point += 1;
            }
        }
        let skin = self.object(
            "Deformer",
            name,
            "Deformer",
            "Skin",
            [leaf("Version", 101), leaf("Link_DeformAcuracy", 50.0)],
        );
        self.connect(skin, geometry);
        let identity = translation([0.0; 3]);
        let mut pose = vec![pose_node(model, identity)];
        for ((bone, this), (points, weights)) in project.skeleton.iter().zip(bones).zip(moved) {
            let node = Node::new("Deformer")
                .with(this.cluster)
                .with(format!("{}\0\u{1}SubDeformer", bone.name))
                .with("Cluster")
                .holding([
                    leaf("Version", 100),
                    Node::new("UserData").with("").with(""),
                    leaf("Indexes", points),
                    leaf("Weights", weights),
                    // From the mesh to the bone, and the bone itself.
                    leaf("Transform", translation(bone.head.map(|c| -c))),
                    leaf("TransformLink", translation(bone.head)),
                ]);
            self.objects.push(node);
            self.connect(this.cluster, skin);
            self.connect(this.model, this.cluster);
            pose.push(pose_node(this.model, translation(bone.head)));
        }
        let children = [
            leaf("Type", "BindPose"),
            leaf("Version", 100),
            leaf("NbPoseNodes", pose.len() as i32),
        ];
        self.object(
            "Pose",
            name,
            "Pose",
            "BindPose",
            children.into_iter().chain(pose),
        );
    }

    /// Keys every bone throughout, and returns the entry of the clip in the list of takes.
    fn animation(&mut self, project: &Project, clip: &Clip, bones: &[Joint]) -> Node {
        let times = times(clip.length);
        let poses: Vec<_> = times.iter().map(|&t| clip.pose_at(t)).collect();
        let keys: Vec<i64> = times.iter().map(|&t| ticks(t)).collect();
        let stack = self.object(
            "AnimationStack",
            &clip.name,
            "AnimStack",
            "",
            [properties([
                time("LocalStart", 0.0),
                time("LocalStop", clip.length),
                time("ReferenceStart", 0.0),
                time("ReferenceStop", clip.length),
            ])],
        );
        // Autodesk's reader drops a layer that has nothing inside it.
        let inside = [properties([])];
        let layer = self.object("AnimationLayer", &clip.name, "AnimLayer", "", inside);
        self.connect(layer, stack);
        for (bone, this) in project.skeleton.iter().zip(bones) {
            let rest = rest(project, &bone.name);
            let poses = poses
                .iter()
                .map(|pose| pose.get(&bone.name).copied().unwrap_or_default());
            let translations: Vec<[f32; 3]> = poses
                .clone()
                .map(|pose| std::array::from_fn(|a| (rest[a] + pose.translation[a]) * SCALE))
                .collect();
            // FBX turns about X, then Y, then Z unless told otherwise, as Ochre does.
            let rotations: Vec<[f32; 3]> = poses.map(|pose| pose.rotation).collect();
            for (channel, short, values) in [
                ("Lcl Translation", "T", translations),
                ("Lcl Rotation", "R", rotations),
            ] {
                let axes = ["d|X", "d|Y", "d|Z"];
                let defaults = axes.iter().zip(values[0]).map(|(axis, value)| {
                    property(axis, "Number", "", "A", [f64::from(value).into()])
                });
                let curves = self.object(
                    "AnimationCurveNode",
                    short,
                    "AnimCurveNode",
                    "",
                    [properties(defaults)],
                );
                self.connect(curves, layer);
                self.connect_to(curves, this.model, channel);
                for (a, axis) in axes.into_iter().enumerate() {
                    let line: Vec<f32> = values.iter().map(|v| v[a]).collect();
                    let curve = self.curve(&keys, line);
                    self.connect_to(curve, curves, axis);
                }
            }
        }
        let span = |name| Node::new(name).with(0i64).with(ticks(clip.length));
        Node::new("Take").with(clip.name.as_str()).holding([
            leaf("FileName", format!("{}.tak", clip.name)),
            span("LocalTime"),
            span("ReferenceTime"),
        ])
    }

    fn curve(&mut self, keys: &[i64], values: Vec<f32>) -> i64 {
        /// Straight from each key to the next.
        const LINEAR: i32 = 4;
        let count = keys.len() as i32;
        self.object(
            "AnimationCurve",
            "",
            "AnimCurve",
            "",
            [
                leaf("Default", f64::from(values[0])),
                leaf("KeyVer", 4008),
                leaf("KeyTime", keys.to_vec()),
                leaf("KeyValueFloat", values),
                // One kind of key, shared by all of them.
                leaf("KeyAttrFlags", vec![LINEAR]),
                leaf("KeyAttrDataFloat", vec![0.0f32; 4]),
                leaf("KeyAttrRefCount", vec![count]),
            ],
        )
    }

    /// The records of the whole file.
    fn document(self, takes: Vec<Node>) -> Vec<Node> {
        let header = Node::new("FBXHeaderExtension").holding([
            leaf("FBXHeaderVersion", 1003),
            leaf("FBXVersion", 7400),
            leaf("Creator", "Ochre"),
        ]);
        let settings = Node::new("GlobalSettings").holding([
            leaf("Version", 1000),
            properties([
                integer("UpAxis", 1),
                integer("UpAxisSign", 1),
                integer("FrontAxis", 2),
                integer("FrontAxisSign", 1),
                integer("CoordAxis", 0),
                integer("CoordAxisSign", 1),
                integer("OriginalUpAxis", 1),
                integer("OriginalUpAxisSign", 1),
                number("UnitScaleFactor", 1.0),
                number("OriginalUnitScaleFactor", 1.0),
                // 30 frames a second, the rate the clips are sampled at.
                choice("TimeMode", 6),
            ]),
        ]);
        let documents = Node::new("Documents").holding([
            leaf("Count", 1),
            Node::new("Document")
                .with(1i64)
                .with("Scene")
                .with("Scene")
                .holding([leaf("RootNode", ROOT)]),
        ]);
        let mut kinds = BTreeMap::from([("GlobalSettings", 1)]);
        for object in &self.objects {
            *kinds.entry(object.name).or_insert(0) += 1;
        }
        let definitions = Node::new("Definitions")
            .holding([
                leaf("Version", 100),
                leaf("Count", kinds.values().sum::<i32>()),
            ])
            .holding(
                kinds
                    .into_iter()
                    .map(|(kind, count)| leaf("ObjectType", kind).holding([leaf("Count", count)])),
            );
        vec![
            header,
            leaf("FileId", FILE_ID.to_vec()),
            leaf("CreationTime", CREATION_TIME),
            leaf("Creator", "Ochre"),
            settings,
            documents,
            Node::new("References"),
            definitions,
            Node::new("Objects").holding(self.objects),
            Node::new("Connections").holding(self.connections),
            Node::new("Takes")
                .holding([leaf("Current", "")])
                .holding(takes),
        ]
    }
}

fn pose_node(model: i64, matrix: Vec<f64>) -> Node {
    Node::new("PoseNode").holding([leaf("Node", model), leaf("Matrix", matrix)])
}

/// Triangles with corners of their own for each face, as in the GLB export. `used` are the
/// materials of the mesh, in the order they are connected to it.
fn geometry(textures: &HashMap<&str, Texture>, mesh: &Mesh, used: &[usize]) -> Vec<Node> {
    let mut points = Vec::new();
    let mut polygons = Vec::new();
    let mut normals = Vec::new();
    let mut tangents = Vec::new();
    let mut binormals = Vec::new();
    let mut uvs = Vec::new();
    let mut materials = Vec::new();
    for &(material, _, surface) in &mesh.faces {
        let first = (points.len() / 3) as i32;
        points.extend(doubles(surface.points.iter().flatten().map(|c| c * SCALE)));
        let slot = used.iter().position(|&m| m == material);
        let slot = slot.expect("the mesh lists the materials of its faces") as i32;
        for triangle in &surface.triangles {
            materials.push(slot);
            for (i, &corner) in triangle.iter().enumerate() {
                let index = first + corner as i32;
                // The last corner of a polygon is told apart by being negated.
                polygons.push(if i == 2 { !index } else { index });
                let normal @ [x, y, z] = surface.normals[corner];
                let [a, b, c, _] = tangent(normal);
                normals.extend(doubles(normal));
                tangents.extend(doubles([a, b, c]));
                binormals.extend(doubles([y * c - z * b, z * a - x * c, x * b - y * a]));
                let texture = textures.get(surface.part);
                let [u, v] = texture.map_or([0.0; 2], |t| t.uvs(surface.face)[corner]);
                // FBX counts rows of an image from the bottom.
                uvs.extend(doubles([u, 1.0 - v]));
            }
        }
    }
    let layer = |kind: &'static str, name: &str, mapping: &str, reference: &str| {
        Node::new(kind).with(0).holding([
            leaf("Version", 101),
            leaf("Name", name),
            leaf("MappingInformationType", mapping),
            leaf("ReferenceInformationType", reference),
        ])
    };
    let direct = |kind, data: &'static str, values: Vec<f64>| {
        layer(kind, "", "ByPolygonVertex", "Direct").holding([leaf(data, values)])
    };
    let corners = (uvs.len() / 2) as i32;
    let elements = [
        "LayerElementNormal",
        "LayerElementTangent",
        "LayerElementBinormal",
        "LayerElementUV",
        "LayerElementMaterial",
    ];
    vec![
        leaf("GeometryVersion", 124),
        leaf("Vertices", points),
        leaf("PolygonVertexIndex", polygons),
        direct("LayerElementNormal", "Normals", normals),
        direct("LayerElementTangent", "Tangents", tangents),
        direct("LayerElementBinormal", "Binormals", binormals),
        layer(
            "LayerElementUV",
            "UVMap",
            "ByPolygonVertex",
            "IndexToDirect",
        )
        .holding([
            leaf("UV", uvs),
            leaf("UVIndex", (0..corners).collect::<Vec<i32>>()),
        ]),
        layer("LayerElementMaterial", "", "ByPolygon", "IndexToDirect")
            .holding([leaf("Materials", materials)]),
        Node::new("Layer")
            .with(0)
            .holding([leaf("Version", 100)])
            .holding(elements.map(|kind| {
                Node::new("LayerElement").holding([leaf("Type", kind), leaf("TypedIndex", 0)])
            })),
    ]
}

fn write(nodes: &[Node]) -> Written<Vec<u8>> {
    let mut writer = Writer::new(Cursor::new(Vec::new()), FbxVersion::V7_4)?;
    for node in nodes {
        write_node(&mut writer, node)?;
    }
    let footer = FbxFooter {
        unknown1: Some(&FOOTER_ID),
        ..FbxFooter::default()
    };
    Ok(writer.finalize(&footer)?.into_inner())
}

fn write_node(writer: &mut Writer<Cursor<Vec<u8>>>, node: &Node) -> Written<()> {
    let mut values = writer.new_node(node.name)?;
    for value in &node.values {
        match value {
            Value::Bool(v) => values.append_bool(*v)?,
            Value::I32(v) => values.append_i32(*v)?,
            Value::I64(v) => values.append_i64(*v)?,
            Value::F64(v) => values.append_f64(*v)?,
            Value::Text(v) => values.append_string_direct(v)?,
            Value::Bytes(v) => values.append_binary_direct(v)?,
            Value::I32s(v) => values.append_arr_i32_from_iter(None, v.iter().copied())?,
            Value::I64s(v) => values.append_arr_i64_from_iter(None, v.iter().copied())?,
            Value::F32s(v) => values.append_arr_f32_from_iter(None, v.iter().copied())?,
            Value::F64s(v) => values.append_arr_f64_from_iter(None, v.iter().copied())?,
        }
    }
    for child in &node.children {
        write_node(writer, child)?;
    }
    writer.close_node()
}
