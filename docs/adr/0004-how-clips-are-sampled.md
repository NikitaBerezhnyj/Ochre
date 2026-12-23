# A clip is sampled bone by bone, angle by angle

A bone moves between the keyframes that key that bone; keyframes that leave it out do not hold it, so parts of a body can be timed separately. Each of the three rotation angles and offsets is interpolated on its own, with the easing of the earlier keyframe. This keeps turns of more than 180 degrees (a spinning wheel) exactly as keyed; quaternions were rejected because they always take the short way and would not match the angles a person or AI typed. A looping clip goes from a bone's last keyframe across the end to its first.
