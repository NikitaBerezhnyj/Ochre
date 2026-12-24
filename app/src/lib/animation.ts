import type { Bone, BonePose, Clip, Command, Pose, Vector } from "./document";

/** Seconds between the times the timeline stops at. */
export const STEP = 0.05;

const rest: BonePose = { rotation: [0, 0, 0], translation: [0, 0, 0] };

export const snap = (time: number) => +(Math.round(time / STEP) * STEP).toFixed(2);

export const sameTime = (a: number, b: number) => Math.abs(a - b) < 0.001;

/** The last time a keyframe can be put: the end of a loop is the same moment as its start. */
export const latest = (clip: Clip) => (clip.loop ? Math.max(snap(clip.length - STEP), 0) : clip.length);

export const clamp = (time: number, clip: Clip) => Math.min(Math.max(snap(time), 0), latest(clip));

export const keyAt = (clip: Clip, time: number) => clip.keyframes.find((k) => sameTime(k.time, time));

/**
 * Writes the keyframe at `time`, with `turned` changing one bone of it. A new keyframe
 * holds every bone as it is at that moment, so that a change stays near its own time.
 */
export function keyCommand(
  clip: Clip,
  time: number,
  bones: Bone[],
  now: Pose,
  turned?: { bone: string; rotation: Vector },
): Command {
  const key = keyAt(clip, time);
  const before = clip.keyframes.filter((k) => k.time < time).at(-1);
  const pose: Pose = key ? { ...key.pose } : Object.fromEntries(bones.map((b) => [b.name, now[b.name] ?? rest]));
  if (turned) {
    const old = pose[turned.bone] ?? now[turned.bone] ?? rest;
    pose[turned.bone] = { rotation: turned.rotation, translation: old.translation };
  }
  return {
    type: "set_keyframe",
    clip: clip.name,
    time: key?.time ?? time,
    easing: (key ?? before)?.easing ?? "linear",
    pose,
  };
}

/**
 * Turns one bone at `time`. A bone the clip did not key yet is held at rest in the other
 * keyframes, or its one key would pose the whole clip.
 */
export function turnCommands(
  clip: Clip,
  time: number,
  bones: Bone[],
  now: Pose,
  turned: { bone: string; rotation: Vector },
): Command[] {
  const commands = [keyCommand(clip, time, bones, now, turned)];
  if (!clip.keyframes.some((k) => turned.bone in k.pose)) {
    for (const { time: other, easing, pose } of clip.keyframes) {
      if (sameTime(other, time)) continue;
      const held = { ...pose, [turned.bone]: rest };
      commands.push({ type: "set_keyframe", clip: clip.name, time: other, easing, pose: held });
    }
  }
  return commands;
}

/** A clip that starts with the whole skeleton at rest. */
export function newClip(name: string, bones: Bone[]): Command[] {
  const clip: Clip = { name, length: 1, loop: true, keyframes: [] };
  return [{ type: "add_clip", name, length: 1, loop: true }, keyCommand(clip, 0, bones, {})];
}

/**
 * The same turn written with the angles nearest `near`. Clips blend each angle on its
 * own, so another way of writing a turn would send a bone the long way round.
 */
export function nearest([x, y, z]: Vector, near: Vector): Vector {
  const written = [
    [x, y, z],
    [x + 180, 180 - y, z + 180],
  ].map((angles) => angles.map((a, i) => +(a + 360 * Math.round((near[i] - a) / 360)).toFixed(3)) as Vector);
  const far = (angles: Vector) => angles.reduce((sum, a, i) => sum + Math.abs(a - near[i]), 0);
  return far(written[1]) < far(written[0]) - 0.01 ? written[1] : written[0];
}
