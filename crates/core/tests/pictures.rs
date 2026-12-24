use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{ImageFormat, Rgba, RgbaImage};
use ochre_core::{Command, Editor, Project};
use serde_json::{Value, json};

const GREY: [f32; 3] = [0.5, 0.5, 0.5];
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

fn command(value: Value) -> Command {
    serde_json::from_value(value).unwrap()
}

fn apply(editor: &mut Editor, value: Value) {
    editor.apply(&command(value)).unwrap();
}

fn encoded(image: &RgbaImage, format: ImageFormat) -> String {
    let mut file = Vec::new();
    match format {
        ImageFormat::Jpeg => image::DynamicImage::ImageRgba8(image.clone())
            .to_rgb8()
            .write_to(&mut Cursor::new(&mut file), format),
        _ => image.write_to(&mut Cursor::new(&mut file), format),
    }
    .unwrap();
    STANDARD.encode(file)
}

/// Red and green above, blue and white below.
fn quarters(side: u32) -> RgbaImage {
    RgbaImage::from_fn(side, side, |x, y| match (x < side / 2, y < side / 2) {
        (true, true) => Rgba([255, 0, 0, 255]),
        (false, true) => Rgba([0, 255, 0, 255]),
        (true, false) => Rgba([0, 0, 255, 255]),
        (false, false) => Rgba([255, 255, 255, 255]),
    })
}

fn import(editor: &mut Editor, name: &str, image: &RgbaImage) {
    let data = encoded(image, ImageFormat::Png);
    apply(
        editor,
        json!({"type": "add_picture", "name": name, "data": data}),
    );
}

/// A grey 2 m box called "box" around the origin, with the picture "quarters".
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
    import(&mut editor, "quarters", &quarters(64));
    editor
}

fn sticker(position: [f32; 3], width: f32) -> Value {
    json!({"type": "add_sticker", "name": "box", "sticker": "mark", "picture": "quarters",
           "position": position, "width": width})
}

fn tiles(width: f32) -> Value {
    json!({"type": "paint_picture", "name": "box", "picture": "quarters", "width": width})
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
fn expect_on(project: &Project, part: &str, at: [f32; 3], colour: [f32; 3]) {
    let found = colour_at(project, part, at);
    assert!(
        (0..3).all(|k| (found[k] - colour[k]).abs() < 0.05),
        "{at:?} is {found:?}, not {colour:?}"
    );
}

#[track_caller]
fn expect(project: &Project, at: [f32; 3], colour: [f32; 3]) {
    expect_on(project, "box", at, colour);
}

/// The four quarters of the picture as they should show around the middle of the front.
#[track_caller]
fn expect_upright_on_front(project: &Project) {
    expect(project, [-0.25, 0.25, 1.0], RED);
    expect(project, [0.25, 0.25, 1.0], GREEN);
    expect(project, [-0.25, -0.25, 1.0], BLUE);
    expect(project, [0.25, -0.25, 1.0], WHITE);
}

#[test]
fn a_sticker_lies_upright_where_it_was_put_and_only_there() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.2], 1.0));
    expect_upright_on_front(editor.project());
    expect(editor.project(), [0.75, 0.0, 1.0], GREY);
    // Neither the back nor a side takes it.
    expect(editor.project(), [-0.25, 0.25, -1.0], GREY);
    expect(editor.project(), [1.0, 0.25, 0.75], GREY);
}

#[test]
fn a_sticker_on_a_side_or_on_top_reads_right_from_there() {
    let mut editor = boxed();
    apply(&mut editor, sticker([1.0, 0.0, 0.0], 1.0));
    // Seen from +X, +Z is to the left.
    expect(editor.project(), [1.0, 0.25, 0.25], RED);
    expect(editor.project(), [1.0, 0.25, -0.25], GREEN);
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 1.0, 0.0], 1.0));
    expect(editor.project(), [-0.25, 1.0, -0.25], RED);
    expect(editor.project(), [0.25, 1.0, 0.25], WHITE);
}

#[test]
fn a_sticker_can_be_turned_moved_resized_and_taken_off() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 1.0));
    let change = |value: Value| {
        let mut full = json!({"type": "set_sticker", "name": "box", "sticker": "mark"});
        full.as_object_mut()
            .unwrap()
            .extend(value.as_object().unwrap().clone());
        full
    };
    apply(&mut editor, change(json!({"rotation": 90.0})));
    // A quarter turn counter-clockwise brings the top right to the top left.
    expect(editor.project(), [-0.25, 0.25, 1.0], GREEN);
    apply(
        &mut editor,
        change(json!({"rotation": 0.0, "position": [1.0, 0.0, 0.0], "width": 0.5})),
    );
    expect(editor.project(), [1.0, 0.1, 0.1], RED);
    expect(editor.project(), [1.0, 0.4, 0.4], GREY);
    expect(editor.project(), [-0.25, 0.25, 1.0], GREY);
    apply(
        &mut editor,
        json!({"type": "delete_sticker", "name": "box", "sticker": "mark"}),
    );
    expect_nothing(editor.project());
}

#[track_caller]
fn expect_nothing(project: &Project) {
    assert!(project.parts[0].paint.is_empty());
}

#[test]
fn clear_places_of_a_picture_show_what_is_under() {
    let mut editor = boxed();
    let half = RgbaImage::from_fn(32, 32, |x, _| {
        Rgba([255, 0, 0, if x < 16 { 255 } else { 0 }])
    });
    import(&mut editor, "half", &half);
    apply(
        &mut editor,
        json!({"type": "paint_fill", "name": "box", "color": BLUE}),
    );
    apply(
        &mut editor,
        json!({"type": "add_sticker", "name": "box", "sticker": "half", "picture": "half",
               "position": [0.0, 0.0, 1.0], "width": 1.0}),
    );
    expect(editor.project(), [-0.25, 0.0, 1.0], RED);
    expect(editor.project(), [0.25, 0.0, 1.0], BLUE);
}

#[test]
fn a_fill_repeats_the_picture_and_runs_on_over_cuts() {
    let mut editor = boxed();
    apply(&mut editor, tiles(0.5));
    let samples = |project: &Project| {
        // A repeat is centred on the part's origin.
        for x in [-0.625, -0.125, 0.375] {
            expect(project, [x, 0.125, 1.0], RED);
            expect(project, [x + 0.25, 0.125, 1.0], GREEN);
            expect(project, [x, -0.125, 1.0], BLUE);
        }
        expect(project, [1.0, 0.125, 0.625], RED);
    };
    samples(editor.project());
    apply(
        &mut editor,
        json!({"type": "loop_cut", "name": "box", "edge": {"axis": "y", "position": 0}}),
    );
    apply(
        &mut editor,
        json!({"type": "subdivide_part", "name": "box", "flat": true}),
    );
    samples(editor.project());
}

#[test]
fn a_fill_of_faces_follows_them_when_they_are_cut() {
    let mut editor = boxed();
    let mut fill = tiles(2.0);
    fill["faces"] = json!("+z");
    apply(&mut editor, fill);
    apply(
        &mut editor,
        json!({"type": "subdivide_part", "name": "box", "flat": true}),
    );
    expect(editor.project(), [-0.5, 0.5, 1.0], RED);
    expect(editor.project(), [0.5, -0.5, 1.0], WHITE);
    expect(editor.project(), [1.0, 0.5, 0.5], GREY);
}

#[test]
fn a_mirrored_part_shows_the_mirror_image() {
    let mut editor = boxed();
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "name": "box", "position": [3.0, 0.0, 0.0]}),
    );
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 1.0));
    apply(
        &mut editor,
        json!({"type": "mirror_part", "name": "box", "new_name": "other"}),
    );
    expect(editor.project(), [2.75, 0.25, 1.0], RED);
    expect_on(editor.project(), "other", [-2.75, 0.25, 1.0], RED);
    expect_on(editor.project(), "other", [-3.25, 0.25, 1.0], GREEN);
}

#[test]
fn stickers_keep_to_the_part_when_it_is_turned_and_stretched() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 1.0));
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "name": "box",
               "rotation": [0.0, 90.0, 0.0], "scale": [2.0, 1.0, 3.0]}),
    );
    // The front of the part now faces +X, its right is towards -Z, twice as wide.
    expect(editor.project(), [3.0, 0.25, 0.5], RED);
    expect(editor.project(), [3.0, -0.25, -0.5], WHITE);
}

#[test]
fn pictures_are_saved_with_the_project_and_undone_like_paint() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 1.0));
    let project = editor.project().clone();
    let loaded = Project::from_json(&project.to_json()).unwrap();
    assert_eq!(loaded, project);
    expect_upright_on_front(&loaded);
    assert!(editor.undo());
    expect_nothing(editor.project());
    assert!(editor.undo());
    assert!(editor.project().pictures.is_empty());
    assert!(editor.redo() && editor.redo());
    assert_eq!(editor.project(), &project);
}

#[test]
fn large_pictures_are_scaled_down_and_jpeg_is_read() {
    let mut editor = boxed();
    let data = encoded(&quarters(3000), ImageFormat::Jpeg);
    apply(
        &mut editor,
        json!({"type": "add_picture", "name": "photo", "data": data}),
    );
    let photo = &editor.project().pictures[1].image;
    assert_eq!((photo.width(), photo.height()), (1024, 1024));
}

#[test]
fn a_picture_is_read_from_the_file_a_command_names() {
    let mut command = command(json!({"type": "add_picture", "name": "p", "file": "a.png"}));
    let mut editor = Editor::default();
    assert!(editor.apply(&command).is_err());
    let png = STANDARD
        .decode(encoded(&quarters(4), ImageFormat::Png))
        .unwrap();
    command
        .read_file(|path| {
            assert_eq!(path.to_str(), Some("a.png"));
            Ok(png)
        })
        .unwrap();
    editor.apply(&command).unwrap();
    assert_eq!(editor.project().pictures[0].image.width(), 4);
}

#[test]
fn mistakes_are_refused_and_change_nothing() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 1.0));
    let before = editor.project().clone();
    let text = STANDARD.encode("not a picture");
    for (value, says) in [
        (
            json!({"type": "add_picture", "name": "quarters", "data": encoded(&quarters(4), ImageFormat::Png)}),
            "already a picture",
        ),
        (
            json!({"type": "add_picture", "name": "text", "data": text}),
            "PNG or JPEG",
        ),
        (sticker([0.0, 0.0, 1.0], 1.0), "name of its own"),
        (tiles(0.0), "width"),
        (
            json!({"type": "paint_picture", "name": "box", "picture": "cat", "width": 1.0}),
            "use one of: quarters",
        ),
        (
            json!({"type": "delete_sticker", "name": "box", "sticker": "eye"}),
            "use one of: mark",
        ),
        (
            json!({"type": "delete_picture", "name": "quarters"}),
            "is on box",
        ),
    ] {
        let error = editor.apply(&command(value)).unwrap_err().to_string();
        assert!(error.contains(says), "{error}");
        assert_eq!(editor.project(), &before);
    }
    apply(&mut editor, json!({"type": "clear_paint", "name": "box"}));
    apply(
        &mut editor,
        json!({"type": "delete_picture", "name": "quarters"}),
    );
    assert!(editor.project().pictures.is_empty());
}

#[test]
fn a_sticker_says_where_its_corners_are_in_the_model() {
    let mut editor = boxed();
    apply(&mut editor, sticker([0.0, 0.0, 1.0], 0.5));
    apply(
        &mut editor,
        json!({"type": "set_part_transform", "name": "box", "position": [3.0, 0.0, 0.0]}),
    );
    let project = editor.project();
    let found = project.stickers(&project.parts[0]);
    assert_eq!(found[0].name, "mark");
    assert_eq!(
        found[0].corners,
        [
            [2.75, 0.25, 1.0],
            [3.25, 0.25, 1.0],
            [3.25, -0.25, 1.0],
            [2.75, -0.25, 1.0]
        ]
    );
}
