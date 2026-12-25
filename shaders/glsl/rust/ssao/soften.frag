#version 450
#extension GL_GOOGLE_include_directive : require
#include "lens.glsl"

// Average four by four pixels of the same surface, which removes the pattern
// and keeps the edges.
layout (set = 0, binding = 0) uniform sampler2D depths;
layout (set = 0, binding = 1) uniform sampler2D normals;
layout (set = 0, binding = 2) uniform sampler2D open;

layout (push_constant) uniform Settings {
	vec4 lens;
	float radius;
	uint count;
} settings;

layout (location = 0) in vec2 inAt;

layout (location = 0) out float outOpen;

vec3 place_at(ivec2 pixel, ivec2 size)
{
	float depth = texelFetch(depths, pixel, 0).r;
	return place_of((vec2(pixel) + 0.5) / vec2(size), depth, settings.lens);
}

void main()
{
	ivec2 size = textureSize(depths, 0);
	ivec2 small = textureSize(open, 0);
	ivec2 here = ivec2(gl_FragCoord.xy);
	ivec2 pixel = stands_for(here, small, size);
	vec3 place = place_at(pixel, size);
	vec3 normal = unfold(texelFetch(normals, pixel, 0).xy);
	float sum = 0.0, weights = 0.0;
	for (int y = -2; y <= 2; y++) {
		for (int x = -2; x <= 2; x++) {
			ivec2 other = here + ivec2(x, y);
			if (any(lessThan(other, ivec2(0))) || any(greaterThanEqual(other, small))) {
				continue;
			}
			ivec2 there = stands_for(other, small, size);
			// The outer ones count half, so five make four.
			float weight = (abs(x) == 2 ? 0.5 : 1.0) * (abs(y) == 2 ? 0.5 : 1.0);
			float away = abs(dot(place_at(there, size) - place, normal));
			weight *= max(1.0 - away / (0.15 * settings.radius), 0.0);
			weight *= max(dot(unfold(texelFetch(normals, there, 0).xy), normal), 0.0);
			sum += texelFetch(open, other, 0).r * weight;
			weights += weight;
		}
	}
	outOpen = weights > 0.0 ? sum / weights : texelFetch(open, here, 0).r;
}
