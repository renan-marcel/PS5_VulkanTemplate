#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec2 inAt;

// The light that the air sends to the camera, and how much of the scene is left.
layout (location = 0) out vec4 outColor;

float sun_at(vec3 place)
{
	for (uint i = 0; i < air.count; i++) {
		vec3 there = (air.maps[i] * vec4(place, 1.0)).xyz;
		if (all(lessThan(abs(there), vec3(1.0)))) {
			return textureGrad(map, vec4(there.xy * 0.5 + 0.5, i, there.z), vec2(0.0), vec2(0.0));
		}
	}
	return 1.0;
}

void main()
{
	ivec2 size = textureSize(depths, 0);
	// Rounding must be that of the passes that read this image.
	ivec2 small = ivec2(round(gl_FragCoord.xy / inAt));
	ivec2 pixel = stands_for(ivec2(gl_FragCoord.xy), small, size);
	float away = away_of(texelFetch(depths, pixel, 0).r, air.lens);
	vec2 at = (vec2(pixel) + 0.5) / vec2(size) * 2.0 - 1.0;
	// One unit deep, so its length is that of the ray for each unit.
	vec3 way = vec3(at / air.lens.xy, -1.0) * mat3(air.view);
	float unit = length(way);
	way /= unit;
	// Where the ray enters and leaves the dust.
	vec3 back = 1.0 / mix(way, vec3(1e-6), lessThan(abs(way), vec3(1e-6)));
	vec3 a = (air.low.xyz - air.eye.xyz) * back, b = (air.high.xyz - air.eye.xyz) * back;
	vec3 first = min(a, b), last = max(a, b);
	float from = max(max(first.x, max(first.y, first.z)), 0.0);
	float to = min(min(last.x, min(last.y, last.z)), min(away * unit, air.reach));
	if (to <= from) {
		outColor = vec4(0.0, 0.0, 0.0, 1.0);
		return;
	}

	// Each pixel of four by four starts at another place, the same in all frames.
	const uint starts[16] = uint[](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
	uvec2 cell = uvec2(gl_FragCoord.xy) & 3u;
	float start = (float(starts[cell.y * 4 + cell.x]) + 0.5) / 16.0;

	// Dust sends most light on, not back.
	float g = air.light.w;
	float bend = 1.0 + g * g - 2.0 * g * dot(way, air.light.xyz);
	vec3 sun = air.sun.rgb * (1.0 - g * g) / (bend * sqrt(bend));

	vec3 light = vec3(0.0);
	float left = 1.0;
	float stride = (to - from) / float(air.steps);
	// What one step lets through.
	float through = exp(-air.density * stride);
	for (uint i = 0; i < air.steps; i++) {
		vec3 place = air.eye.xyz + way * (from + (float(i) + start) * stride);
		light += (sun * sun_at(place) + air.around.rgb) * left * (1.0 - through);
		left *= through;
	}
	outColor = vec4(light, left);
}
