#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D depths;

layout (location = 0) in vec2 inAt;

// The light that the air sends to the camera, and how much of the scene is left.
layout (location = 0) out vec4 outColor;

void main()
{
	ivec2 size = textureSize(depths, 0);
	// Rounding must be that of the passes that read this image.
	ivec2 small = ivec2(round(gl_FragCoord.xy / inAt));
	ivec2 pixel = stands_for(ivec2(gl_FragCoord.xy), small, size);
	float away = away_of(texelFetch(depths, pixel, 0).r);
	vec2 at = (vec2(pixel) + 0.5) / vec2(size) * 2.0 - 1.0;
	// One unit deep, so its length is that of the ray for each unit.
	vec3 way = to_world(vec3(at / scene.lens.xy, -1.0));
	float unit = length(way);
	float end = min(away * unit, scene.reach);
	way /= unit;

	// Each pixel of four by four starts at another place, the same in all frames.
	const uint starts[16] = uint[](0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
	uvec2 cell = uvec2(gl_FragCoord.xy) & 3u;
	float start = (float(starts[cell.y * 4 + cell.x]) + 0.5) / 16.0;

	// Dust sends most light on, not back.
	const float g = 0.55;
	float bend = 1.0 + g * g - 2.0 * g * dot(way, scene.light.xyz);
	vec3 sun = vec3(1.0, 0.88, 0.68) * 2.4 * (1.0 - g * g) / (bend * sqrt(bend));
	const vec3 around = vec3(0.10, 0.12, 0.16);

	vec3 light = vec3(0.0);
	float left = 1.0;
	float stride = end / float(scene.steps);
	// What one step lets through.
	float through = exp(-scene.density * stride);
	for (uint i = 0; i < scene.steps; i++) {
		vec3 place = scene.eye.xyz + way * (float(i) + start) * stride;
		vec3 there = (scene.from_world * vec4(place, 1.0)).xyz;
		float free = 1.0;
		if (all(lessThan(abs(there), vec3(1.0)))) {
			free = textureGrad(map, vec4(there.xy * 0.5 + 0.5, 0.0, there.z), vec2(0.0), vec2(0.0));
		}
		light += (sun * free + around) * left * (1.0 - through);
		left *= through;
	}
	outColor = vec4(light, left);
}
