#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"
#define LIT 2
#define HEAVEN 0
#define MAP 1
#include "../rays/lit.glsl"

layout (location = 0) out vec4 outColor;

vec3 shade(ivec2 pixel)
{
	return vec3(0.0);
}

// The picture without anything mirrored.
void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy), size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0) {
		outColor = vec4(heaven_at(way_of(pixel, size), 0.0), 1.0);
		return;
	}
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	outColor = vec4(lit(world_of(pixel, size, depth), normal, texelFetch(colors, pixel, 0).rgb), 1.0);
}
