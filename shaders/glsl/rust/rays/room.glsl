// What all passes of a picture know, and the places that the camera sees.
#include "../ssao/lens.glsl"
#include "sky.glsl"

layout (set = 0, binding = 0) uniform Room {
	mat4 projection; // May be moved by less than a pixel.
	mat4 view;
	mat4 back;    // From the camera to the world.
	mat4 map;     // From the world to the light's map.
	vec4 lens;
	vec4 light;   // Its place, and half of its width.
	uvec4 flags;  // Each sample has its own.
	vec4 numbers;
} room;

vec3 to_world(vec3 way)
{
	return mat3(room.back) * way;
}

// The world's place of a pixel with this depth.
vec3 world_of(ivec2 pixel, ivec2 size, float depth)
{
	vec2 at = (vec2(pixel) + 0.5) / vec2(size) + room.projection[2].xy * 0.5;
	return (room.back * vec4(place_of(at, depth, room.lens), 1.0)).xyz;
}

vec3 way_of(ivec2 pixel, ivec2 size)
{
	vec2 at = (vec2(pixel) + 0.5) / vec2(size);
	return to_world(normalize(place_of(at, 1.0, room.lens)));
}

// Light of the lamp that reaches a surface with nothing between.
vec3 lamp(vec3 place, vec3 normal)
{
	vec3 to = room.light.xyz - place;
	float far = dot(to, to);
	return vec3(1.0, 0.88, 0.70) * 16.0 * max(dot(normal, to * inversesqrt(far)), 0.0) / (4.0 + far);
}

const float DUSK = 0.45;

// Bright light never leaves the range of the screen.
vec3 expose(vec3 light)
{
	return 1.0 - exp(-1.35 * light);
}
