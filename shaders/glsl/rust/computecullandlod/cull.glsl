// Choose what to draw. With HIDE, boxes behind others are left out too.
#define LODS 5

layout (local_size_x = 64) in;

struct Object {
	vec4 ball; // Middle and radius.
	vec4 turn; // With HIDE, the first three are half of its box.
};

struct Command {
	uint indices;
	uint copies;
	uint first_index;
	int vertex_offset;
	uint first_copy;
};

layout (set = 0, binding = 0) uniform View {
	vec4 planes[6]; // Points inside are in front of all of them.
	vec4 eye;
	vec4 limits;    // Each level goes this many radii far. The last has no end.
	uint count;
	uint capacity;  // Room for each level.
	uint test;
	uint hide;      // Leave out what is behind others.
	mat4 all;       // From the world to the picture.
} view;
layout (set = 0, binding = 1) readonly buffer Objects { Object objects[]; };
layout (set = 0, binding = 2) buffer Commands {
	Command commands[LODS];
	uint dropped;
	uint hidden;
};
layout (set = 0, binding = 3) writeonly buffer Ids { uint ids[]; };

#ifdef HIDE
// The farthest depth that a camera sees anywhere in a part of the picture.
layout (set = 0, binding = 4) uniform sampler2D depths;

// Only true if nothing of the box can be seen. Every doubt keeps it.
bool behind(vec3 middle, vec3 size)
{
	vec2 low = vec2(1e9), high = vec2(-1e9);
	float near = 1.0;
	for (int i = 0; i < 8; i++) {
		vec3 side = vec3(i & 1, i >> 1 & 1, i >> 2) * 2.0 - 1.0;
		vec4 corner = view.all * vec4(middle + side * size, 1.0);
		if (corner.z <= 0.0 || corner.w <= 0.0) {
			// It is partly beside or behind the camera.
			return false;
		}
		vec3 at = corner.xyz / corner.w;
		low = min(low, at.xy);
		high = max(high, at.xy);
		near = min(near, at.z);
	}
	ivec2 extent = textureSize(depths, 0);
	vec2 room = vec2(extent);
	// A little more than the box, for the last bits.
	ivec2 from = ivec2(floor(clamp((low * 0.5 + 0.5) * room - 0.05, vec2(0.0), room - 1.0)));
	ivec2 to = ivec2(floor(clamp((high * 0.5 + 0.5) * room + 0.05, vec2(0.0), room - 1.0)));
	// The level where it touches at most two by two texels.
	int level = 0;
	while (any(greaterThan((to >> level) - (from >> level), ivec2(1)))) {
		level++;
	}
	// Not textureSize: llvmpipe answers with the level of another invocation.
	ivec2 last = max(extent >> level, 1) - 1;
	from = min(from >> level, last);
	to = min(to >> level, last);
	float far = max(texelFetch(depths, from, level).r, texelFetch(depths, to, level).r);
	far = max(far, texelFetch(depths, ivec2(from.x, to.y), level).r);
	far = max(far, texelFetch(depths, ivec2(to.x, from.y), level).r);
	return near > far + 3e-7;
}
#endif

void main()
{
	uint id = gl_GlobalInvocationID.x;
	if (id >= view.count) {
		return;
	}
	vec4 ball = objects[id].ball;
	if (view.test != 0) {
		for (int i = 0; i < 6; i++) {
			if (dot(view.planes[i].xyz, ball.xyz) + view.planes[i].w < -ball.w) {
				return;
			}
		}
	}
#ifdef HIDE
	if (view.hide != 0 && behind(ball.xyz, objects[id].turn.xyz)) {
		atomicAdd(hidden, 1);
		return;
	}
#endif
	vec3 way = ball.xyz - view.eye.xyz;
	float away = dot(way, way);
	uint lod = 0;
	while (lod < LODS - 1) {
		float limit = ball.w * view.limits[lod];
		if (away < limit * limit) {
			break;
		}
		lod++;
	}
	uint at = atomicAdd(commands[lod].copies, 1);
	if (at < view.capacity) {
		ids[lod * view.capacity + at] = id;
	} else {
		// No room. Taking it back leaves exactly the number that fit.
		atomicAdd(commands[lod].copies, 0xffffffffu);
		atomicAdd(dropped, 1);
	}
}
