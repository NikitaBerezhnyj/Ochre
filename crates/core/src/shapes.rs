//! Vertices and faces of the basic shapes, centred on the origin.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::Error;

/// Keeps a mistyped count from allocating gigabytes.
const MAX_COUNT: usize = 256;

pub(crate) type Mesh = (Vec<[f32; 3]>, Vec<Vec<usize>>);

pub(crate) fn cuboid(size: [f32; 3]) -> Result<Mesh, Error> {
    for side in size {
        positive("size", side)?;
    }
    let [x, y, z] = size.map(|side| side / 2.0);
    // Bit 0 of the index picks the X side, bit 1 the Y side, bit 2 the Z side.
    let vertices = (0..8)
        .map(|i| {
            let side = |bit, half: f32| if i & bit == 0 { -half } else { half };
            [side(1, x), side(2, y), side(4, z)]
        })
        .collect();
    let faces = [
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    Ok((vertices, faces.map(Vec::from).into()))
}

pub(crate) fn plane(size: [f32; 2]) -> Result<Mesh, Error> {
    for side in size {
        positive("size", side)?;
    }
    let [x, z] = size.map(|side| side / 2.0);
    let vertices = vec![[-x, 0.0, -z], [-x, 0.0, z], [x, 0.0, z], [x, 0.0, -z]];
    Ok((vertices, vec![vec![0, 1, 2, 3]]))
}

pub(crate) fn cylinder(radius: f32, height: f32, segments: usize) -> Result<Mesh, Error> {
    positive("radius", radius)?;
    positive("height", height)?;
    let half = height / 2.0;
    revolved(&[[radius, -half], [radius, half]], segments)
}

pub(crate) fn cone(radius: f32, height: f32, segments: usize) -> Result<Mesh, Error> {
    positive("radius", radius)?;
    positive("height", height)?;
    let half = height / 2.0;
    revolved(&[[radius, -half], [0.0, half]], segments)
}

pub(crate) fn sphere(radius: f32, segments: usize, rings: usize) -> Result<Mesh, Error> {
    positive("radius", radius)?;
    count("rings", rings, 2)?;
    let profile: Vec<[f32; 2]> = (0..=rings)
        .map(|i| {
            let angle = PI * i as f32 / rings as f32 - FRAC_PI_2;
            // The poles must be exactly on the axis to become single vertices.
            let across = if i == 0 || i == rings {
                0.0
            } else {
                angle.cos()
            };
            [radius * across, radius * angle.sin()]
        })
        .collect();
    revolved(&profile, segments)
}

pub(crate) fn capsule(
    radius: f32,
    height: f32,
    segments: usize,
    rings: usize,
) -> Result<Mesh, Error> {
    positive("radius", radius)?;
    positive("height", height)?;
    count("rings", rings, 1)?;
    let straight = height / 2.0 - radius;
    if straight <= 0.0 {
        return Err(Error::new(
            "a capsule's height includes its round ends, so it must be more than twice the radius; use a sphere otherwise",
        ));
    }
    let angle = |i: usize| FRAC_PI_2 * i as f32 / rings as f32;
    let bottom = (0..=rings).map(|i| {
        let (sin, cos) = angle(i).sin_cos();
        [radius * sin, -straight - radius * cos]
    });
    let top = (0..=rings).map(|i| {
        let (sin, cos) = angle(i).sin_cos();
        let across = if i == rings { 0.0 } else { cos };
        [radius * across, straight + radius * sin]
    });
    revolved(&bottom.chain(top).collect::<Vec<_>>(), segments)
}

/// Turns a line of `[radius, y]` points around the Y axis. An end off the axis
/// is closed with a flat cap, so the result is always a closed shape.
pub(crate) fn revolved(profile: &[[f32; 2]], segments: usize) -> Result<Mesh, Error> {
    count("segments", segments, 3)?;
    count("the number of profile points", profile.len(), 2)?;
    let last = profile.len() - 1;
    for (i, &[radius, y]) in profile.iter().enumerate() {
        if !(radius.is_finite() && radius >= 0.0 && y.is_finite()) {
            return Err(Error::new(
                "profile points are [radius, y] with a radius of 0 or more",
            ));
        }
        if radius == 0.0 && i != 0 && i != last {
            return Err(Error::new(
                "only the first and last profile points can have radius 0",
            ));
        }
    }
    if profile.windows(2).any(|pair| pair[0] == pair[1]) || profile[0] == profile[last] {
        return Err(Error::new(
            "neighbouring profile points, and the first and last, must differ",
        ));
    }

    // Twice the area between the line and the axis, negative for a line drawn downwards.
    let area: f32 = profile
        .windows(2)
        .map(|p| (p[0][0] + p[1][0]) * (p[1][1] - p[0][1]))
        .sum();
    if area == 0.0 {
        return Err(Error::new(
            "the profile encloses no volume, its points must go up or down",
        ));
    }
    let mut profile = profile.to_vec();
    if area < 0.0 {
        profile.reverse();
    }

    let mut vertices = Vec::new();
    let rings: Vec<Vec<usize>> = profile
        .iter()
        .map(|&[radius, y]| {
            let first = vertices.len();
            if radius == 0.0 {
                vertices.push([0.0, y, 0.0]);
                return vec![first; segments];
            }
            vertices.extend((0..segments).map(|j| {
                let (sin, cos) = (2.0 * PI * j as f32 / segments as f32).sin_cos();
                [radius * sin, y, radius * cos]
            }));
            (first..vertices.len()).collect()
        })
        .collect();

    let mut faces = Vec::new();
    for pair in rings.windows(2) {
        let (low, high) = (&pair[0], &pair[1]);
        for j in 0..segments {
            let next = (j + 1) % segments;
            let mut face = vec![low[j], low[next], high[next], high[j]];
            face.dedup();
            faces.push(face);
        }
    }
    if profile[0][0] > 0.0 {
        faces.push(rings[0].iter().rev().copied().collect());
    }
    if profile[last][0] > 0.0 {
        faces.push(rings[last].clone());
    }
    Ok((vertices, faces))
}

fn positive(what: &str, value: f32) -> Result<(), Error> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(Error::new(format!("{what} must be more than 0")))
    }
}

fn count(what: &str, value: usize, min: usize) -> Result<(), Error> {
    if (min..=MAX_COUNT).contains(&value) {
        Ok(())
    } else {
        Err(Error::new(format!(
            "{what} must be from {min} to {MAX_COUNT}"
        )))
    }
}
