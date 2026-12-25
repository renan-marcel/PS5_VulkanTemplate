// The triangles of a world, and what each object in it is made of.
#extension GL_EXT_nonuniform_qualifier : require

#ifndef WORLD
#define WORLD 0
#endif

struct Thing {
	uint index;    // Its first corner.
	uint vertex;   // Its first vertex.
	uint material;
	uint id;
};

struct Material {
	vec3 color;
	uint kind;
	vec4 numbers; // Each kind has its own.
};

layout (set = WORLD, binding = 3, std430) readonly buffer Vertices { float numbers[]; } vertices;
layout (set = WORLD, binding = 4, std430) readonly buffer Indices { uint corners[]; } indices;
layout (set = WORLD, binding = 5, std430) readonly buffer Things { Thing things[]; };
layout (set = WORLD, binding = 6, std430) readonly buffer Materials { Material materials[]; };

// As in the space of the object itself.
struct Corner {
	vec3 place;
	vec3 normal;
	vec3 color;
};

vec3 numbers(uint at)
{
	return vec3(vertices.numbers[at], vertices.numbers[at + 1], vertices.numbers[at + 2]);
}

// `inside` is where a ray hit the triangle.
Corner corner(Thing thing, uint triangle, vec2 inside)
{
	vec3 parts = vec3(1.0 - inside.x - inside.y, inside);
	Corner result = Corner(vec3(0.0), vec3(0.0), vec3(0.0));
	for (int i = 0; i < 3; i++) {
		uint at = (thing.vertex + indices.corners[thing.index + triangle * 3 + i]) * 14;
		result.place += numbers(at) * parts[i];
		result.normal += numbers(at + 3) * parts[i];
		result.color += numbers(at + 8) * parts[i];
	}
	return result;
}

// Out of a closed surface, from its corners alone. Its length says nothing.
vec3 out_of(Thing thing, uint triangle)
{
	vec3 at[3];
	for (int i = 0; i < 3; i++) {
		at[i] = numbers((thing.vertex + indices.corners[thing.index + triangle * 3 + i]) * 14);
	}
	return cross(at[1] - at[0], at[2] - at[0]);
}
