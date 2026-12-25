#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (set = 0, binding = 2) uniform sampler2DArray rocks;

layout (constant_id = 0) const bool LINES = false;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in float inParts;

layout (location = 0) out vec4 outColor;

void main()
{
	if (LINES) {
		outColor = vec4(0.02, 0.02, 0.03, 1.0);
		return;
	}
	float away = distance(scene.eye.xyz, inPosition);
	// Slopes over about a pixel, but at least over a texel.
	float wide = max(scene.side / float(textureSize(heights, 0).x), away * 1.5 / scene.zoom);
	vec2 place = inPosition.xz;
	float slope_x = height_at(place + vec2(wide, 0.0)) - height_at(place - vec2(wide, 0.0));
	float slope_z = height_at(place + vec2(0.0, wide)) - height_at(place - vec2(0.0, wide));
	vec3 normal = normalize(vec3(-slope_x, 2.0 * wide, -slope_z));
	float high = inPosition.y / scene.height;

	float patch_ = noise(place * 0.045) * 0.6 + noise(place * 0.21) * 0.4;
	vec3 side = abs(normal);
	vec3 part = side / (side.x + side.y + side.z);
	vec3 at = inPosition * 0.11;
	vec3 rock = texture(rocks, vec3(at.zy, 1.0)).rgb * part.x + texture(rocks, vec3(at.xz, 1.0)).rgb * part.y
		+ texture(rocks, vec3(at.xy, 1.0)).rgb * part.z;
	rock = mix(rock, vec3(dot(rock, vec3(0.3, 0.6, 0.1))), 0.45) * vec3(1.02, 0.96, 0.90);
	vec3 grass = mix(vec3(0.18, 0.27, 0.10), vec3(0.38, 0.38, 0.17), patch_) * (0.75 + 0.5 * dot(rock, vec3(0.6)));
	vec3 snow = vec3(0.90, 0.93, 0.98);
	float flat_ = normal.y + (patch_ - 0.5) * 0.12;
	vec3 color = mix(rock, grass, smoothstep(0.74, 0.86, flat_) * smoothstep(0.52, 0.34, high + (patch_ - 0.5) * 0.15));
	color = mix(color, snow, smoothstep(0.62, 0.76, flat_) * smoothstep(0.42, 0.56, high + (patch_ - 0.5) * 0.12));
	if (scene.density != 0) {
		// From few parts to many: blue, green, yellow, red.
		float level = clamp(log2(inParts) / 6.0, 0.0, 1.0) * 3.0;
		vec3 paint = level < 1.0 ? mix(vec3(0.12, 0.30, 0.85), vec3(0.15, 0.75, 0.35), level)
			: level < 2.0 ? mix(vec3(0.15, 0.75, 0.35), vec3(0.98, 0.80, 0.15), level - 1.0)
			: mix(vec3(0.98, 0.80, 0.15), vec3(0.92, 0.18, 0.12), level - 2.0);
		color = paint;
	}
	vec3 light = scene.light.xyz;
	float diffuse = max(dot(normal, light), 0.0);
	vec3 around = mix(vec3(0.17, 0.16, 0.17), vec3(0.34, 0.41, 0.54), normal.y);
	color *= around + diffuse * vec3(1.20, 1.04, 0.82);
	vec3 way = (inPosition - scene.eye.xyz) / away;
	vec3 air = mix(vec3(0.62, 0.70, 0.80), vec3(0.95, 0.82, 0.62), pow(max(dot(way, light), 0.0), 6.0));
	color = mix(color, air, (1.0 - exp(-pow(away / 620.0, 1.5))) * 0.92);
	outColor = vec4(color, 1.0);
}
