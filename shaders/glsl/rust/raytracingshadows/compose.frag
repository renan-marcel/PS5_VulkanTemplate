#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"

layout (set = 2, binding = 0) uniform sampler2D mask;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

vec3 shade(ivec2 pixel)
{
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	if (room.flags.x != 0) {
		return depth < 1.0 ? fitting(mask, pixel).rrr : vec3(1.0);
	}
	if (depth >= 1.0) {
		return expose(sky(way_of(pixel, size)) * DUSK);
	}
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	vec3 light = around(normal) * DUSK;
	light += lamp(world_of(pixel, size, depth), normal) * fitting(mask, pixel).r;
	return expose(texelFetch(colors, pixel, 0).rgb * light);
}

void main()
{
	outColor = vec4(enlarged(inAt), 1.0);
}
