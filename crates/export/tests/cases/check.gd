# Compares the exported model, as Godot loads it, with expected.json.
extends SceneTree

var failed := false
# A script error ends only the function it is in, so each check reports reaching its end.
var finished := 0


func expect(ok: bool, what: String) -> void:
	if not ok:
		failed = true
		printerr("ochre: ", what)


func _initialize() -> void:
	var expected: Dictionary = JSON.parse_string(FileAccess.get_file_as_string("res://expected.json"))
	var path := "res://" + str(expected.model)
	var packed := load(path) as PackedScene
	var fbx := path.ends_with(".fbx")
	var document: GLTFDocument = FBXDocument.new() if fbx else GLTFDocument.new()
	var state: GLTFState = FBXState.new() if fbx else GLTFState.new()
	if packed == null or document.append_from_file(path, state) != OK:
		printerr("ochre: ", path, " did not load")
		quit(1)
		return
	# The editor's import thins out keyframes and rounds off their corners, so exact poses
	# are compared in the scene read straight from the file, keeping the tracks of bones
	# that stay at rest (the last argument).
	await check(packed.instantiate(), expected, false)
	await check(document.generate_scene(state, 30.0, false, false), expected, true)
	if failed or finished != 2:
		quit(1)
		return
	print("ochre: all checks passed")
	quit()


func check(scene: Node, expected: Dictionary, exact: bool) -> void:
	root.add_child(scene)
	# Global transforms exist only once the tree has started.
	await process_frame

	var skeletons := scene.find_children("*", "Skeleton3D", true, false)
	var bones: Array = expected.bones
	expect(skeletons.size() == (0 if bones.is_empty() else 1), "skeletons: %d" % skeletons.size())
	var skeleton: Skeleton3D = skeletons[0] if skeletons.size() == 1 else null
	if skeleton != null:
		var names := []
		for i in skeleton.get_bone_count():
			names.append(skeleton.get_bone_name(i))
		names.sort()
		var wanted := bones.duplicate()
		wanted.sort()
		expect(names == wanted, "bones: %s" % [names])

	var meshes := scene.find_children("*", "MeshInstance3D", true, false)
	var triangles := 0
	var surfaces := 0
	var materials := {}
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			surfaces += 1
			triangles += instance.mesh.surface_get_arrays(s)[Mesh.ARRAY_INDEX].size() / 3
			var material := instance.mesh.surface_get_material(s) as BaseMaterial3D
			materials[material.resource_name] = material.albedo_color
			# A painted part's material is named after the part too.
			var finish: Array = expected.finish[material.resource_name.get_slice(" (", 0)]
			expect(absf(material.roughness - finish[0]) < 0.01 and absf(material.metallic - finish[1]) < 0.01,
				"%s has roughness %f and metallic %f, not %s" % [material.resource_name, material.roughness, material.metallic, finish])
	expect(triangles == int(expected.triangles), "triangles: %d" % triangles)
	expect(surfaces == int(expected.surfaces), "surfaces: %d" % surfaces)
	expect(materials.size() == expected.materials.size(), "materials: %s" % [materials])
	for name: String in expected.materials:
		var c: Array = expected.materials[name]
		var found: Color = materials.get(name, Color.BLACK)
		expect(found.is_equal_approx(Color(c[0], c[1], c[2])), "%s is %s" % [name, found])

	var players := scene.find_children("*", "AnimationPlayer", true, false)
	var player: AnimationPlayer = players[0] if players.size() == 1 else null
	var clips := []
	if player != null:
		clips = Array(player.get_animation_list())
	clips.sort()
	var wanted_clips: Array = expected.clips.keys()
	wanted_clips.sort()
	expect(clips == wanted_clips, "clips: %s" % [clips])

	# Before any clip is played, so the model is at rest.
	var box := posed_box(meshes, skeleton)
	var rest: Array = expected.rest
	expect(absf(box.size.y - (rest[1][1] - rest[0][1])) < 0.002, "the model is %s m high" % box.size.y)
	expect(box.position.distance_to(vector(rest[0])) < 0.002, "low corner %s, not %s" % [box.position, rest[0]])
	expect(box.end.distance_to(vector(rest[1])) < 0.002, "high corner %s, not %s" % [box.end, rest[1]])

	if expected.has("shading"):
		check_shading(meshes, expected.shading)

	if expected.has("paint"):
		check_paint(meshes, expected.paint)

	if expected.has("bent"):
		check_bent(meshes, skeleton, player, expected.bent)

	# What follows needs the bones and clips to be there.
	if failed:
		return

	for clip: String in expected.clips:
		var length := player.get_animation(clip).length
		expect(absf(length - expected.clips[clip]) < 0.001, "%s lasts %f s" % [clip, length])

	var seen := []
	for pose: Dictionary in expected.poses:
		player.play(pose.clip)
		player.seek(pose.time, true)
		var at := "%s at %s s" % [pose.clip, pose.time]
		if exact:
			for i in bones.size():
				var bone := skeleton.find_bone(bones[i])
				var head: Vector3 = skeleton.global_transform * skeleton.get_bone_global_pose(bone).origin
				expect(head.distance_to(vector(pose.heads[i])) < 0.002, "%s: %s is at %s, not %s" % [at, bones[i], head, pose.heads[i]])
			box = posed_box(meshes, skeleton)
			expect(box.position.distance_to(vector(pose.bounds[0])) < 0.002, "%s: low corner %s, not %s" % [at, box.position, pose.bounds[0]])
			expect(box.end.distance_to(vector(pose.bounds[1])) < 0.002, "%s: high corner %s, not %s" % [at, box.end, pose.bounds[1]])
		var rotations := []
		for i in skeleton.get_bone_count():
			rotations.append(skeleton.get_bone_pose_rotation(i))
		seen.append(rotations)
	if seen.size() > 1:
		expect(seen[0] != seen[1], "the pose is the same at two times")
	scene.free()
	finished += 1


# Every vertex must have the normal exported for a corner at its place.
func check_shading(meshes: Array, shading: Array) -> void:
	var wrong := 0
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			var arrays := instance.mesh.surface_get_arrays(s)
			var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
			var normals: PackedVector3Array = arrays[Mesh.ARRAY_NORMAL]
			for v in points.size():
				var found := shading.any(func(pair: Array) -> bool:
					return points[v].distance_to(vector(pair[0])) < 0.001 and normals[v].dot(vector(pair[1])) > 0.9999)
				if not found:
					wrong += 1
	expect(wrong == 0, "%d vertices have another normal" % wrong)


# The texture must have these colours at these places.
func check_paint(meshes: Array, spots: Array) -> void:
	for spot: Array in spots:
		var found: Variant = colour_at(meshes, vector(spot[0]))
		var c: Array = spot[1]
		var right: bool = found != null and absf(found.r - c[0]) < 0.03 and absf(found.g - c[1]) < 0.03 and absf(found.b - c[2]) < 0.03
		expect(right, "%s is painted %s, not %s" % [spot[0], found, c])


# The colour of the texture where a point lies on the model, or null.
func colour_at(meshes: Array, at: Vector3) -> Variant:
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			var material := instance.mesh.surface_get_material(s) as BaseMaterial3D
			if material.albedo_texture == null:
				continue
			var arrays := instance.mesh.surface_get_arrays(s)
			var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
			var uvs: PackedVector2Array = arrays[Mesh.ARRAY_TEX_UV]
			var indices: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
			for i in range(0, indices.size(), 3):
				var corners := []
				for k in 3:
					corners.append(instance.global_transform * points[indices[i + k]])
				var plane := Plane(corners[0], corners[1], corners[2])
				if absf(plane.distance_to(at)) > 0.002:
					continue
				var weights := Geometry3D.get_triangle_barycentric_coords(at, corners[0], corners[1], corners[2])
				if weights.x < -0.001 or weights.y < -0.001 or weights.z < -0.001:
					continue
				var uv := uvs[indices[i]] * weights.x + uvs[indices[i + 1]] * weights.y + uvs[indices[i + 2]] * weights.z
				var image := material.albedo_texture.get_image()
				if image.is_compressed():
					image.decompress()
				return image.get_pixelv(Vector2i(uv * Vector2(image.get_size())))
	# Only painted surfaces are looked at, so an unpainted place shows its material.
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			var material := instance.mesh.surface_get_material(s) as BaseMaterial3D
			if material.albedo_texture == null and (instance.global_transform * instance.mesh.get_aabb()).grow(0.002).has_point(at):
				return material.albedo_color
	return null


func vector(v: Array) -> Vector3:
	return Vector3(v[0], v[1], v[2])


# Every vertex, found by where it rests, must be skinned to where it was exported to go.
func check_bent(meshes: Array, skeleton: Skeleton3D, player: AnimationPlayer, bent: Dictionary) -> void:
	player.play(bent.clip)
	player.seek(bent.time, true)
	var wrong := 0
	var count := 0
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			var points: PackedVector3Array = instance.mesh.surface_get_arrays(s)[Mesh.ARRAY_VERTEX]
			var posed := posed_points(instance, s, skeleton)
			for v in points.size():
				count += 1
				var found: bool = bent.points.any(func(pair: Array) -> bool:
					return points[v].distance_to(vector(pair[0])) < 0.002 and posed[v].distance_to(vector(pair[1])) < 0.002)
				if not found:
					wrong += 1
	expect(count > 0 and wrong == 0, "%d of %d bent vertices are elsewhere" % [wrong, count])


# The box around every vertex, skinned here as the graphics card would do it.
func posed_box(meshes: Array, skeleton: Skeleton3D) -> AABB:
	var box := AABB()
	var first := true
	for instance: MeshInstance3D in meshes:
		for s in instance.mesh.get_surface_count():
			for point: Vector3 in posed_points(instance, s, skeleton):
				if first:
					box = AABB(point, Vector3.ZERO)
					first = false
				else:
					box = box.expand(point)
	return box


# The vertices of a surface, skinned here as the graphics card would do it.
func posed_points(instance: MeshInstance3D, surface: int, skeleton: Skeleton3D) -> PackedVector3Array:
	var arrays := instance.mesh.surface_get_arrays(surface)
	var points: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var result := PackedVector3Array()
	for v in points.size():
		if instance.skin == null:
			result.append(instance.global_transform * points[v])
			continue
		var joints: PackedInt32Array = arrays[Mesh.ARRAY_BONES]
		var weights: PackedFloat32Array = arrays[Mesh.ARRAY_WEIGHTS]
		var influences := joints.size() / points.size()
		var point := Vector3.ZERO
		for i in influences:
			var bind := joints[v * influences + i]
			var bone := instance.skin.get_bind_bone(bind)
			if bone < 0:
				bone = skeleton.find_bone(instance.skin.get_bind_name(bind))
			var moved := skeleton.global_transform * skeleton.get_bone_global_pose(bone) * instance.skin.get_bind_pose(bind) * points[v]
			point += moved * weights[v * influences + i]
		result.append(point)
	return result
