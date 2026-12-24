#version 450
#extension GL_GOOGLE_include_directive : require
#include "lens.glsl"

// How much of what is around each point is open: 1 without anything near.
layout (set = 0, binding = 0) uniform sampler2D depths;
layout (set = 0, binding = 1) uniform sampler2D normals;

layout (push_constant) uniform Settings {
	vec4 lens;
	float radius; // Meters.
	uint count;
} settings;

layout (location = 0) in vec2 inAt;

layout (location = 0) out float outOpen;

// Sixteen turns that repeat every four pixels, which the next pass averages.
const float TURNS[16] = float[](
	0.0, 8.0, 2.0, 10.0,
	12.0, 4.0, 14.0, 6.0,
	3.0, 11.0, 1.0, 9.0,
	15.0, 7.0, 13.0, 5.0);

void main()
{
	ivec2 size = textureSize(depths, 0);
	ivec2 pixel = min(ivec2(inAt * vec2(size)), size - 1);
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0) {
		outOpen = 1.0;
		return;
	}
	vec3 place = place_of((vec2(pixel) + 0.5) / vec2(size), depth, settings.lens);
	vec3 normal = unfold(texelFetch(normals, pixel, 0).xy);
	vec3 side = abs(normal.x) > 0.7 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0);
	side = normalize(side - normal * dot(side, normal));
	mat3 around = mat3(side, cross(normal, side), normal);

	ivec2 cell = ivec2(gl_FragCoord.xy) & 3;
	float turn = TURNS[cell.y * 4 + cell.x] / 16.0;
	// Farther pixels cover more of a surface, whose depth is less exact.
	float slack = 0.02 * settings.radius + 0.0015 * -place.z;
	float hidden = 0.0;
	for (uint i = 0; i < settings.count; i++) {
		// A spiral over the half sphere, with more points where light counts more.
		float part = (float(i) + 0.5) / float(settings.count);
		float angle = float(i) * 2.39996323 + turn * 6.28318531;
		vec3 way = vec3(vec2(cos(angle), sin(angle)) * sqrt(part), sqrt(1.0 - part));
		float far = fract(float(i) * 0.61803399 + turn);
		vec3 point = place + around * way * settings.radius * mix(0.08, 1.0, far * far);
		if (point.z > -0.001) {
			continue;
		}
		vec2 at = at_of(point, settings.lens);
		if (any(lessThan(at, vec2(0.0))) || any(greaterThanEqual(at, vec2(1.0)))) {
			continue;
		}
		float there = texelFetch(depths, ivec2(at * vec2(size)), 0).r;
		float z = place_of(at, there, settings.lens).z;
		// What is much closer to the camera is another object, not a corner.
		float near = smoothstep(0.0, 1.0, settings.radius / max(abs(place.z - z), 1e-4));
		hidden += z >= point.z + slack ? near : 0.0;
	}
	outOpen = 1.0 - hidden / float(settings.count);
}
