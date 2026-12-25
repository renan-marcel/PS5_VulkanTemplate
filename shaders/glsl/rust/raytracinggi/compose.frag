#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"

layout (set = 2, binding = 0) uniform sampler2D direct;
layout (set = 2, binding = 1) uniform sampler2D bounced;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

// Flags: 1 for the direct light alone and 2 for the other, and red and green
// swapped.
vec3 shade(ivec2 pixel)
{
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0) {
		return vec3(0.0);
	}
	vec4 surface = texelFetch(colors, pixel, 0);
	vec3 color = room.flags.y != 0 ? surface.grb : surface.rgb;
	if (surface.a >= 0.999) {
		// The lamp itself. Its back is dark.
		vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
		return room.flags.x == 2 || normal.y > 0.0 ? vec3(0.0) : expose(vec3(1.0, 0.86, 0.66) * room.numbers.x);
	}
	vec3 light = vec3(0.0);
	if (room.flags.x != 2) {
		light += fitting(direct, pixel).rgb;
	}
	if (room.flags.x != 1) {
		light += fitting(bounced, pixel).rgb;
	}
	return expose(color * light);
}

void main()
{
	outColor = vec4(enlarged(inAt), 1.0);
}
