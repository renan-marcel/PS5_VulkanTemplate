#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "waves.glsl"
#include "../common/noise.glsl"

layout (set = 1, binding = 0) uniform sampler2D mirror;
layout (set = 1, binding = 1) uniform sampler2D under;
layout (set = 1, binding = 2) uniform sampler2D depths;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec2 inPlace;

layout (location = 0) out vec4 outColor;

// How far in front of the camera the scene without water is.
float away_at(vec2 at)
{
	return scene.lens.w / (textureLod(depths, at, 0.0).r + scene.lens.z);
}

void main()
{
	vec2 at = gl_FragCoord.xy / scene.size;
	if (scene.only != 0) {
		outColor = scene.only == 1 ? textureLod(mirror, at, 0.0) : textureLod(under, at, 0.0);
		return;
	}
	vec3 way = inPosition - scene.eye.xyz;
	float away = length(way), front = 1.0 / gl_FragCoord.w;
	vec3 to_eye = -way / away;
	// Far waves are smaller than a pixel.
	vec3 normal = waves(inPlace, 8).normal;
	normal = normalize(mix(normal, vec3(0.0, 1.0, 0.0), smoothstep(12.0, 60.0, away)));
	// How the slope looks in the picture.
	vec2 bend = mat3(scene.view)[0].xy * normal.x + mat3(scene.view)[2].xy * normal.z;
	bend.y *= sign(scene.projection[1][1]);

	float deep = max(away_at(at) - front, 0.0);
	vec2 below = at + bend * min(deep, 1.2) * 0.45 / front;
	float bottom = away_at(below);
	if (bottom < front) {
		// Something over the water is there, so this must not show it.
		below = at;
		bottom = away_at(at);
	}
	float path = max(bottom - front, 0.0) * away / front;
	vec3 seen = textureLod(under, below, 0.0).rgb * exp(-path * vec3(0.36, 0.10, 0.085));
	seen = mix(seen, vec3(0.03, 0.17, 0.19), 1.0 - exp(-path * 0.10));

	vec3 image = textureLod(mirror, at + bend * vec2(0.10, 0.16), 0.0).rgb;
	float edge = 0.02 + 0.98 * pow(1.0 - max(dot(normal, to_eye), 0.0), 5.0);
	vec3 color = mix(seen, image, edge);
	vec3 half_way = normalize(scene.light.xyz + to_eye);
	color += vec3(1.0, 0.85, 0.6) * pow(max(dot(normal, half_way), 0.0), 700.0) * 1.6;

	// Foam where something is right behind the surface, and after an impact.
	float touch = distance(scene.eye.xyz + way * away_at(at) / front, inPosition);
	float bubbles = noise(inPlace * 14.0 + scene.time * 0.7) * 0.6 + noise(inPlace * 37.0 - scene.time) * 0.4;
	float foam = smoothstep(0.30, 0.02, touch + (bubbles - 0.5) * 0.22);
	for (int i = 0; i < 4; i++) {
		float age = scene.time - scene.impacts[i].z;
		if (scene.impacts[i].w > 0.0 && age > 0.0) {
			float from = distance(inPlace, scene.impacts[i].xy);
			float wide = 0.35 + 0.35 * min(age, 1.5);
			foam = max(foam, exp(-age * 0.75) * smoothstep(wide, wide * 0.3, from + (bubbles - 0.5) * 0.6));
		}
	}
	outColor = vec4(mix(color, vec3(0.90, 0.93, 0.94), foam * smoothstep(0.25, 0.65, bubbles) * 0.9), 1.0);
}
