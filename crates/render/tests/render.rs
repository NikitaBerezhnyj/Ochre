use ochre_core::{Command, Editor, Project};
use ochre_render::{Image, View, render};
use serde_json::{Value, json};

const SIZE: u32 = 200;
const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

fn build(commands: Value) -> Project {
    let mut all = vec![
        json!({"type": "add_material", "name": "red", "color": RED}),
        json!({"type": "add_material", "name": "green", "color": GREEN}),
        json!({"type": "add_material", "name": "blue", "color": BLUE}),
    ];
    all.extend(commands.as_array().unwrap().clone());
    let commands: Vec<Command> = serde_json::from_value(all.into()).unwrap();
    let mut editor = Editor::default();
    editor.apply_batch(&commands).unwrap();
    editor.project().clone()
}

fn cube(name: &str, material: &str, size: f32, position: [f32; 3]) -> Value {
    json!({"type": "add_box", "name": name, "material": material,
           "size": [size, size, size], "position": position})
}

fn one(project: &Project, view: View) -> Image {
    render(project, &[view], SIZE, None, false).unwrap()
}

/// Which pure material a pixel shows, whatever its shade.
fn hue([r, g, b]: [u8; 3]) -> Option<char> {
    match (r, g, b) {
        (1.., 0, 0) => Some('r'),
        (0, 1.., 0) => Some('g'),
        (0, 0, 1..) => Some('b'),
        _ => None,
    }
}

/// Left, top, right and bottom of the pixels of one material, ends excluded.
fn area(image: &Image, wanted: char) -> Option<[u32; 4]> {
    let mut found: Option<[u32; 4]> = None;
    for y in 0..image.height {
        for x in 0..image.width {
            if hue(image.pixel(x, y)) == Some(wanted) {
                let [l, t, r, b] = found.unwrap_or([x, y, x + 1, y + 1]);
                found = Some([l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)]);
            }
        }
    }
    found
}

fn count(image: &Image, wanted: char) -> usize {
    image
        .pixels
        .iter()
        .filter(|&&p| hue(p) == Some(wanted))
        .count()
}

/// A tall red post with a green marker on its left (+X) and a blue one in front (+Z).
fn marked() -> Project {
    build(json!([
        {"type": "add_box", "name": "post", "material": "red",
         "size": [1, 4, 1], "position": [0, 2, 0]},
        cube("left", "green", 1.0, [1.5, 3.0, 0.0]),
        cube("front", "blue", 1.0, [0.0, 1.0, 1.5]),
    ]))
}

fn centre(image: &Image, wanted: char) -> [f32; 2] {
    let [l, t, r, b] = area(image, wanted).expect("the marker is visible");
    [(l + r) as f32 / 2.0, (t + b) as f32 / 2.0]
}

#[test]
fn each_view_looks_from_its_side() {
    let project = marked();
    let middle = SIZE as f32 / 2.0;
    let post = |view| {
        let image = one(&project, view);
        let red = centre(&image, 'r');
        (image, red)
    };

    let (image, red) = post(View::Front);
    assert!(centre(&image, 'g')[0] > red[0], "+X is on the right");
    assert!(centre(&image, 'g')[1] < middle, "up is up");
    assert!(centre(&image, 'b')[1] > middle);

    let (image, red) = post(View::Back);
    assert!(centre(&image, 'g')[0] < red[0], "+X is on the left");
    assert_eq!(count(&image, 'b'), 0, "the post hides the front marker");

    let (image, red) = post(View::Left);
    assert!(centre(&image, 'b')[0] < red[0], "+Z is on the left");
    assert!(count(&image, 'g') > 0, "the left marker is nearest");

    let (image, red) = post(View::Right);
    assert!(centre(&image, 'b')[0] > red[0], "+Z is on the right");
    assert_eq!(count(&image, 'g'), 0, "the post hides the left marker");

    let (image, red) = post(View::Top);
    assert!(centre(&image, 'g')[0] > red[0]);
    assert!(
        centre(&image, 'b')[1] > red[1],
        "the front is at the bottom"
    );

    let (image, _) = post(View::ThreeQuarter);
    assert!(centre(&image, 'g')[0] > centre(&image, 'b')[0]);
    assert!(count(&image, 'r') > 0);
}

#[test]
fn every_view_frames_the_model() {
    let project = build(json!([
        {"type": "add_box", "name": "slab", "material": "red",
         "size": [4, 2, 1], "position": [10, 5, -3]},
    ]));
    // Width and height seen, in metres.
    let seen = [
        (View::Front, 4.0, 2.0),
        (View::Back, 4.0, 2.0),
        (View::Left, 1.0, 2.0),
        (View::Right, 1.0, 2.0),
        (View::Top, 4.0, 1.0),
    ];
    for (view, width, height) in seen {
        let [l, t, r, b] = area(&one(&project, view), 'r').unwrap();
        let scale = 0.84 * SIZE as f32 / f32::max(width, height);
        let near = |found: u32, expected: f32| (found as f32 - expected).abs() <= 2.0;
        let middle = SIZE as f32 / 2.0;
        assert!(near(l, middle - width * scale / 2.0), "{view:?} left {l}");
        assert!(near(r, middle + width * scale / 2.0), "{view:?} right {r}");
        assert!(near(t, middle - height * scale / 2.0), "{view:?} top {t}");
        assert!(
            near(b, middle + height * scale / 2.0),
            "{view:?} bottom {b}"
        );
    }
    let [l, t, r, b] = area(&one(&project, View::ThreeQuarter), 'r').unwrap();
    assert!(l > 0 && t > 0 && r < SIZE && b < SIZE);
    assert!(r - l > SIZE * 3 / 4);
}

#[test]
fn nearer_faces_hide_farther_ones_in_any_order() {
    let near = cube("near", "red", 1.0, [0.0, 2.0, 2.0]);
    let far = cube("far", "green", 2.0, [0.0, 2.0, -2.0]);
    for parts in [json!([near, far]), json!([far, near])] {
        let project = build(parts);
        let front = one(&project, View::Front);
        assert_eq!(hue(front.pixel(SIZE / 2, SIZE / 2)), Some('r'));
        assert!(count(&front, 'g') > count(&front, 'r'), "a green frame");
        let back = one(&project, View::Back);
        assert_eq!(hue(back.pixel(SIZE / 2, SIZE / 2)), Some('g'));
        assert_eq!(count(&back, 'r'), 0);
    }
}

#[test]
fn a_part_is_scaled_turned_and_moved() {
    let project = build(json!([
        {"type": "add_box", "name": "bar", "material": "red", "size": [1, 1, 1]},
        {"type": "set_part_transform", "name": "bar", "position": [0, 3, 0],
         "rotation": [0, 90, 90], "scale": [4, 1, 1]},
    ]));
    // Long along X, turned a quarter about Y onto Z, then about Z, which leaves it there.
    let [l, _, r, _] = area(&one(&project, View::Front), 'r').unwrap();
    let [side_l, side_t, side_r, side_b] = area(&one(&project, View::Left), 'r').unwrap();
    assert!(r - l > SIZE * 3 / 4 && side_r - side_l > SIZE * 3 / 4);
    assert!(side_b - side_t < SIZE / 4);
}

#[test]
fn a_concave_face_leaves_its_notch_empty() {
    let project = build(json!([
        {"type": "add_part", "name": "l", "material": "red",
         "vertices": [[0, 0, 0], [2, 0, 0], [2, 1, 0], [1, 1, 0], [1, 2, 0], [0, 2, 0]],
         "faces": [[0, 1, 2, 3, 4, 5]]},
    ]));
    for view in [View::Front, View::Back] {
        let image = one(&project, view);
        let [l, t, r, b] = area(&image, 'r').unwrap();
        let box_area = ((r - l) * (b - t)) as f32;
        let covered = count(&image, 'r') as f32 / box_area;
        assert!((covered - 0.75).abs() < 0.02, "{view:?} covers {covered}");
        let notch = if view == View::Front { r - 10 } else { l + 10 };
        assert_eq!(hue(image.pixel(notch, t + 10)), None);
    }
}

#[test]
fn several_views_are_tiled_in_order() {
    let project = marked();
    let sheet = render(&project, &View::ALL, SIZE, None, false).unwrap();
    assert_eq!((sheet.width, sheet.height), (3 * SIZE + 2, 2 * SIZE + 1));
    for (i, view) in View::ALL.into_iter().enumerate() {
        let alone = one(&project, view);
        let (left, top) = (i as u32 % 3 * (SIZE + 1), i as u32 / 3 * (SIZE + 1));
        for y in 0..SIZE {
            for x in 0..SIZE {
                assert_eq!(sheet.pixel(left + x, top + y), alone.pixel(x, y));
            }
        }
    }
}

#[test]
fn labels_mark_only_the_visible_faces_of_one_part() {
    let project = build(json!([
        cube("body", "red", 1.0, [0.0, 0.5, 0.0]),
        cube("other", "green", 1.0, [3.0, 0.5, 0.0]),
    ]));
    let plain = one(&project, View::Front);
    let labelled = render(&project, &[View::Front], SIZE, Some("body"), false).unwrap();
    let white = |image: &Image| image.pixels.iter().filter(|&&p| p == [255; 3]).count();
    assert_eq!(white(&plain), 0);
    assert!(white(&labelled) > 0);
    assert_eq!(count(&labelled, 'g'), count(&plain, 'g'));

    let [l, t, r, b] = area(&plain, 'r').unwrap();
    for (x, y) in [(l, t + 5), (r - 1, t + 5), (l + 5, t), (l + 5, b - 1)] {
        assert_eq!(labelled.pixel(x, y), [0; 3], "outline at {x} {y}");
    }

    // Only face 4, the front, is seen: its digit is centred on the box.
    let (x, y) = ((l + r - 1) / 2, (t + b - 1) / 2);
    let lit: Vec<String> = (y - 2..=y + 2)
        .map(|row| {
            (x - 1..=x + 1)
                .map(|column| {
                    if labelled.pixel(column, row) == [255; 3] {
                        '#'
                    } else {
                        '.'
                    }
                })
                .collect()
        })
        .collect();
    assert_eq!(lit, ["#.#", "#.#", "###", "..#", "..#"]);
}

#[test]
fn a_floor_grid_is_drawn_even_in_an_empty_project() {
    let empty = Project::default();
    let top = one(&empty, View::Top);
    let background = top.pixel(0, 0);
    let lines = top.pixels.iter().filter(|&&p| p != background).count();
    assert!(lines > SIZE as usize, "{lines}");

    // Edge-on the floor is one line.
    let front = one(&empty, View::Front);
    let rows = (0..SIZE)
        .filter(|&y| (0..SIZE).any(|x| front.pixel(x, y) != background))
        .count();
    assert_eq!(rows, 1);
}

#[test]
fn the_floor_does_not_show_through_a_plane_lying_on_it() {
    let project = build(json!([
        {"type": "add_plane", "name": "rug", "material": "red", "size": [2, 2]},
    ]));
    let image = one(&project, View::Top);
    let [l, t, r, b] = area(&image, 'r').unwrap();
    assert_eq!(count(&image, 'r'), ((r - l) * (b - t)) as usize);
}

#[test]
fn an_image_becomes_a_png() {
    let image = one(&marked(), View::Front);
    let bytes = image.to_png();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (SIZE, SIZE));
    assert_eq!(pixels, image.pixels.as_flattened());
}

#[test]
fn impossible_requests_say_why() {
    let project = marked();
    let message = |result: Result<Image, ochre_core::Error>| result.unwrap_err().to_string();
    assert!(message(render(&project, &[], SIZE, None, false)).contains("view"));
    assert!(message(render(&project, &View::ALL, 10_000, None, false)).contains("size"));
    assert!(message(render(&project, &View::ALL, SIZE, Some("tail"), false)).contains("tail"));
}

#[test]
fn a_very_long_part_seen_end_on_still_renders_quickly() {
    let project = build(json!([
        {"type": "add_box", "name": "rod", "material": "red",
         "size": [0.01, 0.01, 100000], "position": [0, 1, 0]},
    ]));
    let started = std::time::Instant::now();
    let image = one(&project, View::Front);
    assert!(count(&image, 'r') > 0);
    assert!(started.elapsed().as_secs() < 5);
}

const BONE: [u8; 3] = [255, 214, 0];

#[test]
fn bones_are_drawn_over_the_model_on_request() {
    let project = build(json!([
        cube("body", "red", 2.0, [0.0, 1.0, 0.0]),
        {"type": "add_bone", "name": "low", "head": [0.0, 0.5, 0.0]},
        {"type": "add_bone", "name": "high", "parent": "low", "head": [0.0, 1.5, 0.0]},
    ]));
    let marked = |image: &Image| image.pixels.iter().filter(|&&p| p == BONE).count();
    assert_eq!(marked(&one(&project, View::Front)), 0);

    let image = render(&project, &[View::Front], SIZE, None, true).unwrap();
    let scale = 0.84 * SIZE as f32 / 2.0;
    let middle = SIZE / 2;
    // Both joints are inside the box, and so is the line between them.
    let half = (0.5 * scale) as u32;
    for y in [middle - half, middle, middle + half] {
        assert_eq!(image.pixel(middle, y), BONE, "at height {y}");
    }
    assert_eq!(hue(image.pixel(middle + 20, middle)), Some('r'));
}

#[test]
fn joints_outside_the_model_are_framed() {
    let project = build(json!([
        {"type": "add_skeleton", "preset": "humanoid", "height": 1.8},
    ]));
    let image = render(&project, &[View::Front], SIZE, None, true).unwrap();
    let rows: Vec<u32> = (0..SIZE)
        .filter(|&y| (0..SIZE).any(|x| image.pixel(x, y) == BONE))
        .collect();
    let height = rows[rows.len() - 1] - rows[0];
    assert!(height > SIZE * 3 / 4, "{height}");
}

#[test]
fn a_smooth_part_is_shaded_without_steps() {
    let shades = |commands: Value| {
        let mut all = vec![cube("ball", "red", 1.0, [0.0, 0.5, 0.0])];
        all.extend(commands.as_array().unwrap().clone());
        let image = one(&build(all.into()), View::ThreeQuarter);
        let mut shades: Vec<u8> = image
            .pixels
            .iter()
            .filter(|&&p| hue(p) == Some('r'))
            .map(|p| p[0])
            .collect();
        shades.sort_unstable();
        shades.dedup();
        shades.len()
    };
    let flat = shades(json!([{"type": "subdivide_part", "name": "ball"}]));
    let smooth = shades(json!([
        {"type": "subdivide_part", "name": "ball"},
        {"type": "set_part_smooth", "name": "ball", "smooth": true},
    ]));
    assert!(flat <= 12, "{flat}");
    assert!(smooth > 40, "{smooth}");
}

#[test]
fn paint_shows_where_it_was_put() {
    let project = build(json!([
        cube("block", "blue", 1.0, [0.0, 0.5, 0.0]),
        // Towards the model's left and high up on the front.
        {"type": "paint_brush", "name": "block", "color": RED,
         "points": [[0.25, 0.25, 0.5]], "radius": 0.15},
    ]));
    let front = one(&project, View::Front);
    let [left, top, right, bottom] = area(&front, 'r').unwrap();
    assert!(
        left > SIZE / 2 && right < SIZE * 3 / 4 + 20,
        "{left} {right}"
    );
    assert!(bottom < SIZE / 2 && top > 20, "{top} {bottom}");
    assert!(count(&front, 'b') > count(&front, 'r') * 5);
    assert_eq!(area(&one(&project, View::Back), 'r'), None);
}
