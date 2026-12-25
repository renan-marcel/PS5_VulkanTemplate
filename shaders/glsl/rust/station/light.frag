#version 450
#extension GL_GOOGLE_include_directive : require
#include "images.glsl"

// The whole picture's light, brighter than one where it must be.
layout (location = 0) out vec4 outColor;

float sun_at(vec3 place, vec3 side, float away)
{
	if (scene.maps_used == 0) {
		return 1.0;
	}
	uint at = 0;
	while (at + 1 < scene.maps_used && away > scene.ends[at]) {
		at++;
	}
	if (away > scene.ends[at]) {
		return 1.0;
	}
	float texel = scene.texels[at];
	vec3 there = (scene.maps[at] * vec4(place + side * texel * 2.0, 1.0)).xyz;
	there.xy = there.xy * 0.5 + 0.5;
	vec2 pixel = 1.0 / vec2(textureSize(map, 0).xy);
	float sum = 0.0;
	for (int i = 0; i < 9; i++) {
		vec2 step = vec2(i % 3 - 1, i / 3 - 1) * pixel * 1.2;
		sum += textureGrad(map, vec4(there.xy + step, at, there.z), vec2(0.0), vec2(0.0));
	}
	return sum / 9.0;
}

void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	float depth = texelFetch(depths, pixel, 0).r;
	vec3 glow = texelFetch(glows, pixel, 0).rgb * 4.0;
	if (depth >= 1.0) {
		outColor = vec4(glow, 1.0);
		return;
	}
	float away = away_of(depth, scene.lens);
	vec3 place = scene.eye.xyz + to_world(place_of(inAt, depth, scene.lens));
	vec4 folded = texelFetch(normals, pixel, 0), color = texelFetch(colors, pixel, 0);
	vec3 side = to_world(unfold(folded.xy)), normal = to_world(unfold(folded.zw));
	vec3 back = normalize(scene.eye.xyz - place);
	int part = part_of(place + side * 0.05);
	float open = (scene.effects & OCCLUSION) != 0 ? textureLod(occlusion, inAt, 0.0).r : 1.0;

	float sun = max(dot(normal, scene.light.xyz), 0.0);
	if (sun > 0.0) {
		sun *= sun_at(place, side, away);
	}
	vec3 middle = normalize(scene.light.xyz + back);
	vec3 light = scene.sun.rgb * sun;
	vec3 gloss = scene.sun.rgb * sun * pow(max(dot(normal, middle), 0.0), 80.0) * color.a * 2.0;

	vec3 lamps = vec3(0.0);
	for (uint i = 0; i < scene.lamps_used; i++) {
		if (int(scene.lamps[i].w) != part) {
			continue;
		}
		vec3 way = scene.lamps[i].xyz - place;
		float square = dot(way, way);
		way *= inversesqrt(square);
		vec3 strong = scene.lamp_colors[i].rgb / (1.0 + square);
		lamps += strong;
		light += strong * max(dot(normal, way), 0.0) * mix(1.0, open, 0.5);
		gloss += strong * pow(max(dot(normal, normalize(way + back)), 0.0), 60.0) * color.a * 2.0;
	}
	// What walls send back inside, and next to nothing outside.
	vec3 around = part == 2 ? vec3(0.030, 0.035, 0.045) : vec3(0.05, 0.055, 0.065) + lamps * 0.22;
	light += around * (0.75 + 0.25 * normal.y) * open;
	outColor = vec4(color.rgb * light + gloss + glow, 1.0);
}
