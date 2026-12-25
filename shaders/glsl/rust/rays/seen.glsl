// For the shaders that trace rays from what the camera sees. With NO_RAYS, only
// for its places.
#ifndef NO_RAYS
layout (set = 1, binding = 0) uniform accelerationStructureEXT scene;
#endif
layout (set = 1, binding = 1) uniform sampler2D depths;
layout (set = 1, binding = 2) uniform sampler2D normals;

struct Start {
	vec3 place;
	vec3 normal; // Of the triangle.
	vec3 fine;   // With small bumps.
	float far;   // From the camera.
};

// Of the pixel that stands for this one, when it sees anything. `lift` keeps
// rays from hitting the surface that they leave.
bool start(ivec2 small, ivec2 small_size, out Start from)
{
	ivec2 size = textureSize(depths, 0);
	ivec2 pixel = stands_for(small, small_size, size);
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0) {
		return false;
	}
	vec4 folded = texelFetch(normals, pixel, 0);
	from.place = world_of(pixel, size, depth);
	from.normal = to_world(unfold(folded.xy));
	from.fine = to_world(unfold(folded.zw));
	from.far = distance(from.place, room.back[3].xyz);
	return true;
}

// Depth has less detail far away. A larger step would move mirrored edges.
vec3 lifted(Start from)
{
	return from.place + from.normal * (0.0005 + 0.0002 * from.far);
}
