//! Keyframes of a clip and the poses between them.

use std::collections::BTreeSet;

use crate::skeleton::other_side;
use crate::{BonePose, Clip, Easing, Error, Keyframe, Pose, Project};

/// Times closer than this, in seconds, name the same keyframe.
const SAME_TIME: f32 = 1e-3;

impl Project {
    /// The same pose seen in a mirror: left and right bones trade places.
    pub fn mirrored_pose(&self, pose: &Pose) -> Pose {
        pose.iter()
            .map(|(bone, pose)| {
                let other = other_side(bone)
                    .filter(|other| self.skeleton.iter().any(|b| &b.name == other))
                    .unwrap_or_else(|| bone.clone());
                // Subtracting from 0 keeps "-0.0" out of the project file.
                let [x, y, z] = pose.rotation;
                let rotation = [x, 0.0 - y, 0.0 - z];
                let [x, y, z] = pose.translation;
                let translation = [0.0 - x, y, z];
                let pose = BonePose {
                    rotation,
                    translation,
                };
                (other, pose)
            })
            .collect()
    }
}

impl Clip {
    /// The pose `time` seconds into the clip. A looping clip repeats for any time; another
    /// holds its first and last keyframes. The clip must be part of a valid project.
    pub fn pose_at(&self, time: f32) -> Pose {
        let time = if self.looping {
            // Just below 0 the remainder can round up to the length itself.
            let wrapped = time.rem_euclid(self.length);
            if wrapped < self.length { wrapped } else { 0.0 }
        } else {
            time
        };
        let bones: BTreeSet<_> = self.keyframes.iter().flat_map(|k| k.pose.keys()).collect();
        bones
            .into_iter()
            .map(|bone| (bone.clone(), self.bone_at(bone, time)))
            .collect()
    }

    /// Only the keyframes that key the bone count. The bone must be keyed somewhere.
    fn bone_at(&self, bone: &str, time: f32) -> BonePose {
        let keys: Vec<(f32, Easing, BonePose)> = self
            .keyframes
            .iter()
            .filter_map(|k| k.pose.get(bone).map(|&pose| (k.time, k.easing, pose)))
            .collect();
        let next = keys.partition_point(|key| key.0 <= time);
        let (first, last) = (keys[0], keys[keys.len() - 1]);
        // Around the seam of a loop the neighbour is at the other end, a length away.
        let before = match next.checked_sub(1) {
            Some(index) => Some(keys[index]),
            None => self
                .looping
                .then_some((last.0 - self.length, last.1, last.2)),
        };
        let after = keys.get(next).copied().or_else(|| {
            self.looping
                .then_some((first.0 + self.length, first.1, first.2))
        });
        match (before, after) {
            (Some((start, easing, from)), Some((end, _, to))) => {
                let done = (time - start) / (end - start);
                let weight = match easing {
                    Easing::Linear => done,
                    Easing::EaseInOut => done * done * (3.0 - 2.0 * done),
                    Easing::Step => 0.0,
                };
                let mix = |a: [f32; 3], b: [f32; 3]| {
                    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight)
                };
                BonePose {
                    rotation: mix(from.rotation, to.rotation),
                    translation: mix(from.translation, to.translation),
                }
            }
            (Some(only), None) | (None, Some(only)) => only.2,
            (None, None) => unreachable!("the bone is keyed"),
        }
    }
}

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

pub(crate) fn keyframe(clip: &Clip, time: f32) -> Result<&Keyframe, Error> {
    existing(clip, time).map(|index| &clip.keyframes[index])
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
