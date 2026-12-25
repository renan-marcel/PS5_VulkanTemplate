#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D depths;
layout (set = 1, binding = 1) uniform sampler2D air;

layout (location = 0) out vec4 outColor;

// Average four by four starts of the rays, but only over the same surface.
void main()
{
	ivec2 size = textureSize(depths, 0), small = textureSize(air, 0);
	ivec2 here = ivec2(gl_FragCoord.xy);
	float away = away_of(texelFetch(depths, stands_for(here, small, size), 0).r);
	vec4 sum = vec4(0.0);
	float weights = 0.0;
	for (int y = -2; y <= 2; y++) {
		for (int x = -2; x <= 2; x++) {
			ivec2 other = here + ivec2(x, y);
			if (any(lessThan(other, ivec2(0))) || any(greaterThanEqual(other, small))) {
				continue;
			}
			float there = away_of(texelFetch(depths, stands_for(other, small, size), 0).r);
			// The outer ones count half, so five make four.
			float weight = (abs(x) == 2 ? 0.5 : 1.0) * (abs(y) == 2 ? 0.5 : 1.0);
			weight *= max(1.0 - abs(there - away) / (0.1 * away), 0.0);
			sum += texelFetch(air, other, 0) * weight;
			weights += weight;
		}
	}
	outColor = sum / weights;
}
