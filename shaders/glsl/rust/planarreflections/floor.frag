#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D mirror;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec4 inScreen;

layout (location = 0) out vec4 outColor;

// For whole numbers. Integers give the same on every GPU, unlike sin.
float random(vec2 place)
{
	uvec2 v = uvec2(ivec2(place)) * uvec2(1597334677u, 3812015801u);
	uint n = (v.x ^ v.y) * 1597334677u;
	return float((n ^ (n >> 15)) >> 8) / 16777215.0;
}

float noise(vec2 place)
{
	vec2 corner = floor(place), part = fract(place);
	part = part * part * (3.0 - 2.0 * part);
	return mix(mix(random(corner), random(corner + vec2(1, 0)), part.x),
		mix(random(corner + vec2(0, 1)), random(corner + vec2(1, 1)), part.x), part.y);
}

void main()
{
	// A point of the floor is at the same place in both views.
	vec2 at = inScreen.xy / inScreen.w * 0.5 + 0.5;
	if (scene.perfect != 0) {
		outColor = textureLod(mirror, at, 0.0);
		return;
	}
	vec2 place = inPosition.xz;
	// Plates of one meter, brushed one way or the other.
	vec2 plate = floor(place);
	vec2 inside = abs(fract(place) - 0.5);
	float seam = smoothstep(0.485, 0.495, max(inside.x, inside.y));
	bool turned = mod(plate.x + plate.y, 2.0) > 0.5;
	vec2 brushed = turned ? place.yx : place;
	float lines = noise(brushed * vec2(6.0, 160.0)) * 0.6 + noise(place * 9.0) * 0.4;
	vec3 metal = vec3(0.34, 0.36, 0.39) * (0.82 + 0.25 * lines + 0.12 * random(plate));

	vec3 to_eye = normalize(scene.eye.xyz - inPosition);
	vec3 light = normalize(scene.light.xyz);
	float shine = pow(max(normalize(light + to_eye).y, 0.0), 60.0);
	vec3 color = metal * (0.45 + 0.55 * light.y) + shine * 0.35 * lines;
	vec3 seen = scene.background.rgb;
	if (scene.mirror != 0) {
		// The brushed lines bend the picture a little.
		vec2 bend = (turned ? vec2(1.0, 0.25) : vec2(0.25, 1.0)) * (lines - 0.5) * 0.004;
		seen = textureLod(mirror, at + bend, 0.0).rgb;
	}
	float edge = pow(1.0 - max(to_eye.y, 0.0), 5.0);
	float part = mix(0.42, 0.95, edge) * (0.80 + 0.20 * lines);
	outColor = vec4(mix(mix(color, seen, part), vec3(0.04), seam * 0.8), 1.0);
}
