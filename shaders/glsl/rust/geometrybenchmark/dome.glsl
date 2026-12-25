// Domes of cells. Both sides of a cell add their height, so its four corners are
// always in one plane, and it does not matter which way the cell is cut.
#define LODS 5
const uint CELLS[LODS] = uint[](8, 6, 4, 2, 1);

struct Object {
	vec4 ball;  // Middle and radius.
	vec4 color;
};

layout (set = 0, binding = 0) uniform View {
	vec4 planes[6];
	vec4 eye;
	vec4 limits;
	uint count;
	uint capacity;
	uint test;
	uint hide;
	mat4 all;
} view;
layout (set = 0, binding = 1, std430) readonly buffer Objects { Object objects[]; };

// A place on the dome. Both parts of `at` go from -1 to 1.
vec4 place(vec4 ball, vec2 at)
{
	precise vec2 high = 1.0 - at * at;
	precise vec3 own = vec3(at.x * 0.6, (high.x + high.y) * 0.25 - 0.25, at.y * 0.6);
	precise vec3 world = ball.xyz + own * ball.w;
	precise vec4 result = view.all[0] * world.x + view.all[1] * world.y + view.all[2] * world.z + view.all[3];
	return result;
}

// Exact for the same corner in every way.
vec2 corner(uvec2 cell, uint cells)
{
	return vec2(cell * 2) / float(cells) - 1.0;
}

// The level of an object, or LODS if the camera does not see it. As cull.glsl.
uint choose(vec4 ball)
{
	for (int i = 0; i < 6; i++) {
		if (dot(view.planes[i].xyz, ball.xyz) + view.planes[i].w < -ball.w) {
			return LODS;
		}
	}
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
	return lod;
}
