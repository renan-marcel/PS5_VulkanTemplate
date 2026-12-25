#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"
#define LIT 2
#define MAP 0
#include "../rays/open.glsl"

layout (set = 2, binding = 1) uniform sampler2D found;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

// Flags: how open each place is alone, and whether to use it at all.
vec3 shade(ivec2 pixel)
{
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	float open = room.flags.y != 0 && depth < 1.0 ? fitting(found, pixel).r : 1.0;
	if (room.flags.x != 0) {
		return vec3(open);
	}
	if (depth >= 1.0) {
		return expose(sky(way_of(pixel, size)) * DUSK);
	}
	vec3 place = world_of(pixel, size, depth);
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	// Only what comes from everywhere. The lamp has its own shadows.
	vec3 light = around(normal) * open + lamp(place, normal) * open_at(place, normal) * 0.6;
	return expose(texelFetch(colors, pixel, 0).rgb * light);
}

void main()
{
	outColor = vec4(enlarged(inAt), 1.0);
}
