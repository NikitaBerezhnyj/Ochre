use ochre_core::{Command, Editor, Project};
use serde_json::{Value, json};

const GREY: [f32; 3] = [0.5, 0.5, 0.5];
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

/// A 2 m box called "box" around the origin.
fn boxed() -> Editor {
    let mut editor = Editor::default();
    apply(
        &mut editor,
        json!({"type": "add_material", "name": "grey", "color": GREY}),
    );
    apply(
        &mut editor,
        json!({"type": "add_box", "name": "box", "material": "grey", "size": [2.0, 2.0, 2.0]}),
    );
    editor
}

fn command(value: Value) -> Command {
    serde_json::from_value(value).unwrap()
}

fn apply(editor: &mut Editor, value: Value) {
    editor.apply(&command(value)).unwrap();
}

fn fill(faces: Value, color: [f32; 3]) -> Value {
    json!({"type": "paint_fill", "name": "box", "faces": faces, "color": color})
}

fn brush(points: Value, radius: f32, softness: f32) -> Value {
    json!({"type": "paint_brush", "name": "box", "color": RED,
           "points": points, "radius": radius, "softness": softness})
}

/// The colour a renderer shows at a point on the surface of a part, in model space.
fn colour_at(project: &Project, part: &str, at: [f32; 3]) -> [f32; 3] {
    let textures = project.textures();
    let texture = &textures[part];
    for surface in project.surfaces().iter().filter(|s| s.part == part) {
        for triangle in &surface.triangles {
            let [a, b, c] = triangle.map(|i| surface.points[i]);
            let Some(weights) = barycentric([a, b, c], at) else {
                continue;
            };
            let uvs = texture.uvs(surface.face);
            let uv =
                std::array::from_fn(|k| (0..3).map(|i| uvs[triangle[i]][k] * weights[i]).sum());
            return texture.sample(uv);
        }
    }
    panic!("no face of {part} passes {at:?}");
}

fn barycentric([a, b, c]: [[f32; 3]; 3], p: [f32; 3]) -> Option<[f32; 3]> {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let below = uu * vv - uv * uv;
    let s = (vv * wu - uv * wv) / below;
    let t = (uu * wv - uv * wu) / below;
    let off = sub(w, std::array::from_fn(|i| u[i] * s + v[i] * t));
    (dot(off, off) < 1e-8 && s >= -1e-4 && t >= -1e-4 && s + t <= 1.0001).then_some([
        1.0 - s - t,
        s,
        t,
    ])
}

#[track_caller]
fn expect(project: &Project, at: [f32; 3], colour: [f32; 3]) {
    let found = colour_at(project, "box", at);
    assert!(
        (0..3).all(|k| (found[k] - colour[k]).abs() < 0.02),
        "{at:?} is {found:?}, not {colour:?}"
    );
}

const FRONT: [f32; 3] = [0.0, 0.0, 1.0];
const BACK: [f32; 3] = [0.0, 0.0, -1.0];
const TOP: [f32; 3] = [0.0, 1.0, 0.0];
const LEFT: [f32; 3] = [1.0, 0.0, 0.0];

#[test]
fn an_unpainted_part_has_no_texture() {
    assert!(boxed().project().textures().is_empty());
}

#[test]
fn fill_covers_chosen_faces_up_to_their_edges() {
    let mut editor = boxed();
    apply(&mut editor, fill(json!("+z"), RED));
    let project = editor.project();
    expect(project, FRONT, RED);
    expect(project, [0.999, 0.999, 1.0], RED);
    expect(project, [-0.999, -0.999, 1.0], RED);
    expect(project, BACK, GREY);
    expect(project, [0.999, 1.0, 0.999], GREY);
}

#[test]
fn later_paint_lies_over_earlier_and_clearing_uncovers_the_material() {
    let mut editor = boxed();
    apply(&mut editor, fill(Value::Null, RED));
    apply(&mut editor, fill(json!("+y"), BLUE));
    expect(editor.project(), TOP, BLUE);
    expect(editor.project(), FRONT, RED);

    apply(
        &mut editor,
        json!({"type": "clear_paint", "name": "box", "faces": "+y"}),
    );
    expect(editor.project(), TOP, GREY);
    expect(editor.project(), FRONT, RED);

    apply(&mut editor, json!({"type": "clear_paint", "name": "box"}));
    assert!(editor.project().textures().is_empty());
}

#[test]
fn a_dab_paints_a_round_spot_and_reaches_round_an_edge() {
    let mut editor = boxed();
    apply(&mut editor, brush(json!([[0.0, 0.0, 1.0]]), 0.3, 0.0));
    apply(&mut editor, brush(json!([[0.0, 1.0, 1.0]]), 0.3, 0.0));
    let project = editor.project();
    expect(project, FRONT, RED);
    expect(project, [0.25, 0.0, 1.0], RED);
    expect(project, [0.35, 0.0, 1.0], GREY);
    expect(project, [0.25, 0.25, 1.0], GREY);
    expect(project, [0.0, 0.85, 1.0], RED);
    expect(project, [0.0, 1.0, 0.85], RED);
    expect(project, BACK, GREY);
}

#[test]
fn an_erasing_brush_uncovers_the_material_even_after_it_changes() {
    let mut editor = boxed();
    apply(&mut editor, fill(Value::Null, RED));
    apply(
        &mut editor,
        json!({"type": "erase_brush", "name": "box", "points": [[0.0, 0.0, 1.0]], "radius": 0.3}),
    );
    expect(editor.project(), FRONT, GREY);
    expect(editor.project(), [0.5, 0.0, 1.0], RED);
    apply(
        &mut editor,
        json!({"type": "set_material", "name": "grey", "color": BLUE}),
    );
    expect(editor.project(), FRONT, BLUE);
}

#[test]
fn a_brush_through_points_draws_a_line() {
    let mut editor = boxed();
    let points = json!([[-0.5, 0.0, 1.0], [0.5, 0.0, 1.0], [0.5, 0.5, 1.0]]);
    apply(&mut editor, brush(points, 0.1, 0.0));
    let project = editor.project();
    for at in [[-0.45, 0.0, 1.0], [0.2, 0.05, 1.0], [0.5, 0.3, 1.0]] {
        expect(project, at, RED);
    }
    expect(project, [0.0, 0.25, 1.0], GREY);
}

#[test]
fn a_soft_brush_fades_towards_its_rim() {
    let mut editor = boxed();
    apply(&mut editor, brush(json!([[0.0, 0.0, 1.0]]), 0.8, 1.0));
    let red = |x: f32| colour_at(editor.project(), "box", [x, 0.0, 1.0])[0];
    assert!(red(0.0) > 0.98);
    assert!((red(0.4) - 0.75).abs() < 0.03, "halfway is {}", red(0.4));
    assert!(red(0.2) > red(0.4) && red(0.4) > red(0.6));
    expect(editor.project(), [0.85, 0.0, 1.0], GREY);
}

#[test]
fn fills_stay_on_all_the_pieces_of_a_cut_face() {
    let cuts = [
        json!({"type": "subdivide_part", "name": "box", "flat": true}),
        json!({"type": "loop_cut", "name": "box", "edge": {"axis": "x", "position": 0.0}, "cuts": 3}),
        json!({"type": "inset_faces", "name": "box", "faces": "+z", "amount": 0.4}),
    ];
    for cut in cuts {
        let mut editor = boxed();
        apply(&mut editor, fill(json!("+z"), RED));
        apply(&mut editor, cut.clone());
        for at in [[-0.8, -0.8, 1.0], [0.8, 0.8, 1.0], [0.1, 0.1, 1.0]] {
            expect(editor.project(), at, RED);
        }
        expect(editor.project(), [0.1, 0.1, -1.0], GREY);
    }
}

#[test]
fn brush_paint_stays_in_place_through_mesh_edits() {
    let mut editor = boxed();
    apply(&mut editor, brush(json!([[0.5, 0.5, 1.0]]), 0.2, 0.0));
    apply(
        &mut editor,
        json!({"type": "subdivide_part", "name": "box", "flat": true}),
    );
    expect(editor.project(), [0.5, 0.5, 1.0], RED);
    expect(editor.project(), [-0.5, -0.5, 1.0], GREY);
}

#[test]
fn paint_follows_the_part_and_is_mirrored_with_it() {
    let mut editor = boxed();
    apply(&mut editor, brush(json!([[0.5, 0.0, 1.0]]), 0.2, 0.0));
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "name": "box", "position": [3.0, 0.0, 0.0]}),
    );
    apply(
        &mut editor,
        json!({"type": "mirror_part", "name": "box", "new_name": "other"}),
    );
    expect(editor.project(), [3.5, 0.0, 1.0], RED);
    let other = |x| colour_at(editor.project(), "other", [x, 0.0, 1.0]);
    assert_eq!(other(-3.5), RED);
    assert!((other(-2.5)[0] - GREY[0]).abs() < 0.02);

    apply(
        &mut editor,
        json!({"type": "set_part_transform", "name": "box", "scale": [-2.0, 1.0, 1.0]}),
    );
    expect(editor.project(), [2.0, 0.0, 1.0], RED);
    expect(editor.project(), [4.0, 0.0, 1.0], GREY);
}

#[test]
fn the_material_still_colours_what_is_not_painted() {
    let mut editor = boxed();
    apply(&mut editor, fill(json!("+z"), RED));
    apply(
        &mut editor,
        json!({"type": "set_material", "name": "grey", "color": BLUE}),
    );
    expect(editor.project(), LEFT, BLUE);
    expect(editor.project(), FRONT, RED);
}

#[test]
fn undo_removes_one_stroke_or_one_batch() {
    let mut editor = boxed();
    apply(&mut editor, fill(json!("+z"), RED));
    let batch = [fill(json!("+y"), RED), fill(json!("+x"), RED)].map(command);
    editor.apply_batch(&batch).unwrap();

    assert!(editor.undo());
    expect(editor.project(), TOP, GREY);
    expect(editor.project(), LEFT, GREY);
    expect(editor.project(), FRONT, RED);
    assert!(editor.undo());
    assert!(editor.project().textures().is_empty());
    assert!(editor.redo());
    expect(editor.project(), FRONT, RED);
}

#[test]
fn paint_is_saved_and_loaded() {
    let mut editor = boxed();
    assert!(!editor.project().to_json().contains("\"paint\""));
    apply(&mut editor, fill(json!([0, 1]), RED));
    apply(&mut editor, brush(json!([[0.0, 0.0, 1.0]]), 0.3, 0.5));
    let loaded = Project::from_json(&editor.project().to_json()).unwrap();
    assert_eq!(&loaded, editor.project());
}

#[test]
fn wrong_paint_is_refused() {
    let mut editor = boxed();
    for wrong in [
        brush(json!([]), 0.1, 0.0),
        brush(json!([[0.0, 0.0, 1.0]]), 0.0, 0.0),
        brush(json!([[0.0, 0.0, 1.0]]), 0.1, 1.5),
        fill(json!([99]), RED),
        fill(json!([]), RED),
        fill(Value::Null, [2.0, 0.0, 0.0]),
    ] {
        assert!(editor.apply(&command(wrong.clone())).is_err(), "{wrong}");
    }
    assert!(editor.project().textures().is_empty());
}

#[test]
fn many_faces_and_faces_without_area_still_bake() {
    let mut editor = boxed();
    apply(
        &mut editor,
        json!({"type": "add_part", "name": "flat", "material": "grey",
               "vertices": [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]],
               "faces": [[0, 1, 2]]}),
    );
    apply(
        &mut editor,
        json!({"type": "paint_fill", "name": "flat", "color": RED}),
    );
    apply(
        &mut editor,
        json!({"type": "add_sphere", "name": "ball", "material": "grey",
               "radius": 1.0, "segments": 128, "rings": 96}),
    );
    apply(
        &mut editor,
        json!({"type": "paint_fill", "name": "ball", "color": RED}),
    );
    let textures = editor.project().textures();
    assert!(textures["ball"].size > textures["flat"].size);
    let inside = |part: &str| {
        let surfaces = editor.project().surfaces();
        surfaces
            .iter()
            .filter(|s| s.part == part)
            .flat_map(|s| textures[part].uvs(s.face))
            .all(|uv| uv.iter().all(|c| (0.0..=1.0).contains(c)))
    };
    assert!(inside("ball") && inside("flat"));
}

#[test]
fn a_small_dab_survives_cutting_the_part_into_many_faces() {
    let mut editor = boxed();
    let dab = [0.03125, 0.03125, 1.0];
    apply(&mut editor, brush(json!([dab]), 0.03, 0.0));
    expect(editor.project(), dab, RED);
    for _ in 0..5 {
        apply(
            &mut editor,
            json!({"type": "subdivide_part", "name": "box", "flat": true}),
        );
    }
    expect(editor.project(), dab, RED);
    expect(editor.project(), [0.1, 0.1, 1.0], GREY);
}
