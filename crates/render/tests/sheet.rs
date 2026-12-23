use ochre_core::{Command, Editor, Project};
use ochre_render::{Image, View, sheet};
use serde_json::{Value, json};

const SIZE: u32 = 100;

/// A blue post standing still and a red box on a bone, which the clip `slide` carries
/// two metres along +X and `swing` turns forward from the joint above it.
fn moving(looping: bool) -> Project {
    let commands: Vec<Command> = serde_json::from_value(json!([
        {"type": "add_material", "name": "red", "color": [1, 0, 0]},
        {"type": "add_material", "name": "blue", "color": [0, 0, 1]},
        {"type": "add_box", "name": "post", "material": "blue",
         "size": [0.5, 3.0, 0.5], "position": [-2.0, 1.5, 0.0]},
        {"type": "add_box", "name": "box", "material": "red",
         "size": [0.5, 1.0, 0.5], "position": [0.0, 1.0, 0.0]},
        {"type": "add_bone", "name": "arm", "head": [0.0, 2.0, 0.0]},
        {"type": "set_part_bone", "name": "box", "bone": "arm"},
        {"type": "add_clip", "name": "slide", "length": 2.0, "loop": looping},
        key("slide", 0.0, json!({"translation": [0, 0, 0]})),
        key("slide", 2.0, json!({"translation": [2, 0, 0]})),
        {"type": "add_clip", "name": "swing", "length": 1.0, "loop": false},
        key("swing", 0.0, json!({"rotation": [0, 0, 0]})),
        key("swing", 1.0, json!({"rotation": [-90, 0, 0]})),
    ]))
    .unwrap();
    let mut editor = Editor::default();
    editor.apply_batch(&commands).unwrap();
    editor.project().clone()
}

fn key(clip: &str, time: f32, pose: Value) -> Value {
    json!({"type": "set_keyframe", "clip": clip, "time": time, "pose": {"arm": pose}})
}

/// The positions, within frame `index`, of the pixels with only the given channel lit.
fn lit(image: &Image, index: u32, channel: usize) -> Vec<[u32; 2]> {
    let columns = (image.width + 1) / (SIZE + 1);
    let (left, top) = (index % columns * (SIZE + 1), index / columns * (SIZE + 1));
    let mut found = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let pixel = image.pixel(left + x, top + y);
            if (0..3).all(|c| (pixel[c] > 0) == (c == channel)) {
                found.push([x, y]);
            }
        }
    }
    found
}

fn centre(pixels: &[[u32; 2]]) -> [f32; 2] {
    assert!(!pixels.is_empty(), "the part is visible");
    std::array::from_fn(|a| pixels.iter().map(|p| p[a] as f32).sum::<f32>() / pixels.len() as f32)
}

const RED: usize = 0;
const BLUE: usize = 2;

#[test]
fn a_moving_part_advances_while_the_framing_stays() {
    let (image, times) = sheet(&moving(false), "slide", View::Front, 3, SIZE).unwrap();
    assert_eq!(times, [0.0, 1.0, 2.0]);
    assert_eq!((image.width, image.height), (201, 201));

    let red = [0, 1, 2].map(|i| centre(&lit(&image, i, RED)));
    assert!(red[1][0] > red[0][0] + 5.0, "{red:?}");
    assert!(red[2][0] > red[1][0] + 5.0, "{red:?}");
    assert!((red[2][1] - red[0][1]).abs() < 1.0, "{red:?}");

    let post = lit(&image, 0, BLUE);
    assert!(!post.is_empty());
    for frame in [1, 2] {
        assert_eq!(lit(&image, frame, BLUE), post);
    }
}

#[test]
fn a_turning_bone_swings_its_part_the_right_way() {
    // Seen from the model's left, its front is on the left of the picture.
    let (image, _) = sheet(&moving(false), "swing", View::Left, 3, SIZE).unwrap();
    let red = [0, 1, 2].map(|i| centre(&lit(&image, i, RED)));
    for [before, after] in [[red[0], red[1]], [red[1], red[2]]] {
        assert!(after[0] < before[0] - 3.0, "forward: {red:?}");
        assert!(after[1] < before[1] - 3.0, "up: {red:?}");
    }
}

#[test]
fn a_loop_does_not_repeat_its_start() {
    let (_, times) = sheet(&moving(true), "slide", View::Front, 4, SIZE).unwrap();
    assert_eq!(times, [0.0, 0.5, 1.0, 1.5]);
}

#[test]
fn one_frame_is_the_start() {
    let (image, times) = sheet(&moving(false), "slide", View::Front, 1, SIZE).unwrap();
    assert_eq!(times, [0.0]);
    assert_eq!((image.width, image.height), (SIZE, SIZE));
}

#[test]
fn says_what_is_wrong_with_the_request() {
    let project = moving(false);
    let error = |clip, frames, size| {
        let result = sheet(&project, clip, View::Front, frames, size);
        result.unwrap_err().to_string()
    };
    assert!(error("jump", 4, SIZE).contains("slide, swing"));
    assert!(error("slide", 0, SIZE).contains("from 1 to 32"));
    assert!(error("slide", 33, SIZE).contains("from 1 to 32"));
    assert!(error("slide", 4, 10).contains("from 64 to 2048"));
}
