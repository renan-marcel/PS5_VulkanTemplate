#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"
#define LIT 2
#define HEAVEN 0
#define MAP 1
#include "../rays/lit.glsl"

layout (set = 2, binding = 2) uniform sampler2D light;
layout (set = 2, binding = 3) uniform sampler2D found;
layout (set = 2, binding = 4) uniform sampler2D under;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

// Flags: the reflections alone, and where they come from: 0 the sky, 1 the flat
// mirror of the floor, 2 an image.
vec3 shade(ivec2 pixel)
{
	ivec2 size = textureSize(depths, 0);
	vec4 surface = texelFetch(colors, pixel, 0);
	vec3 own = texelFetch(light, pixel, 0).rgb;
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0 || surface.a <= 0.0) {
		return room.flags.x != 0 ? vec3(0.0) : expose(own);
	}
	vec3 place = world_of(pixel, size, depth);
	vec3 way = normalize(place - room.back[3].xyz);
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	vec4 answer = vec4(0.0);
	if (room.flags.y == 2) {
		answer = fitting(found, pixel);
	} else if (room.flags.y == 1 && abs(place.y) < 0.01 && normal.y > 0.99) {
		// It was exposed to fit in 8 bits.
		vec4 seen = texelFetch(under, stands_for(pixel, size, textureSize(under, 0)), 0);
		answer = vec4(-log(max(1.0 - seen.rgb, 1.0 / 512.0)) / 1.35, 1.0) * seen.a;
	}
	vec3 mirrored = answer.rgb;
	if (answer.a < 1.0) {
		mirrored += (1.0 - answer.a) * heaven_at(reflect(way, normal), rough_of(surface.a));
	}
	return expose(with_mirrored(room.flags.x != 0 ? vec3(0.0) : own, mirrored, surface.rgb, surface.a, way, normal));
}

void main()
{
	outColor = vec4(enlarged(inAt), 1.0);
}
