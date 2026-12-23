//! Changes to the keyframes of a clip.

use crate::{Clip, Error, Keyframe};

/// Times closer than this, in seconds, name the same keyframe.
const SAME_TIME: f32 = 1e-3;

pub(crate) fn set_keyframe(clip: &mut Clip, key: Keyframe) {
    match find(clip, key.time) {
        Some(index) => clip.keyframes[index] = key,
        None => insert(clip, key),
    }
}

pub(crate) fn move_keyframe(clip: &mut Clip, time: f32, new_time: f32) -> Result<(), Error> {
    let index = existing(clip, time)?;
    if find(clip, new_time).is_some_and(|other| other != index) {
        return Err(Error::new(format!(
            "clip '{}' already has a keyframe at {new_time} s; delete it first",
            clip.name
        )));
    }
    let mut key = clip.keyframes.remove(index);
    key.time = new_time;
    insert(clip, key);
    Ok(())
}

pub(crate) fn delete_keyframe(clip: &mut Clip, time: f32) -> Result<(), Error> {
    let index = existing(clip, time)?;
    clip.keyframes.remove(index);
    Ok(())
}

fn insert(clip: &mut Clip, key: Keyframe) {
    let index = clip.keyframes.partition_point(|k| k.time < key.time);
    clip.keyframes.insert(index, key);
}

fn find(clip: &Clip, time: f32) -> Option<usize> {
    let mut keys = clip.keyframes.iter();
    keys.position(|k| (k.time - time).abs() < SAME_TIME)
}

fn existing(clip: &Clip, time: f32) -> Result<usize, Error> {
    find(clip, time).ok_or_else(|| {
        let times: Vec<_> = clip.keyframes.iter().map(|k| k.time.to_string()).collect();
        let instead = if times.is_empty() {
            "it has none yet, add one with set_keyframe".to_owned()
        } else {
            format!("its keyframes are at {} s", times.join(", "))
        };
        Error::new(format!(
            "clip '{}' has no keyframe at {time} s; {instead}",
            clip.name
        ))
    })
}
