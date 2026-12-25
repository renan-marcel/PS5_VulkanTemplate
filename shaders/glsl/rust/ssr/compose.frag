#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D depths;
layout (set = 1, binding = 3) uniform samplerCube around;
layout (set = 1, binding = 4) uniform sampler2D light;
layout (set = 1, binding = 5) uniform sampler2D found;
layout (set = 1, binding = 6) uniform sampler2D mirror;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

// The small image at this pixel, only from points of the same surface.
vec4 found_at(vec3 place, vec3 normal, ivec2 size)
{
	ivec2 small = textureSize(found, 0);
	vec2 at = inAt * vec2(small) - 0.5;
	ivec2 corner = ivec2(floor(at));
	vec2 part = at - vec2(corner);
	vec4 sum = vec4(0.0);
	float weights = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 step = ivec2(i & 1, i >> 1);
		ivec2 other = clamp(corner + step, ivec2(0), small - 1);
		ivec2 there = stands_for(other, small, size);
		vec3 seen = place_of((vec2(there) + 0.5) / vec2(size), texelFetch(depths, there, 0).r, scene.lens);
		vec2 close = mix(1.0 - part, part, vec2(step));
		float same = max(1.0 - abs(dot(seen - place, normal)) / 0.05, 0.0);
		float weight = close.x * close.y * same + 1e-5;
		sum += texelFetch(found, other, 0) * weight;
		weights += weight;
	}
	return sum / weights;
}

void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	vec3 color = texelFetch(light, pixel, 0).rgb;
	vec4 surface = texelFetch(colors, pixel, 0);
	if (depth >= 1.0 || surface.a <= 0.0) {
		outColor = vec4(scene.sure != 0 ? vec3(0.0, 0.0, 0.25) : color, 1.0);
		return;
	}
	vec3 place = place_of(inAt, depth, scene.lens);
	vec4 folded = texelFetch(normals, pixel, 0);
	vec3 side = unfold(folded.xy), normal = unfold(folded.zw);
	vec3 way = normalize(place);
	vec4 answer = vec4(0.0);
	if (scene.way == 2) {
		answer = found_at(place, side, size);
	} else if (scene.way == 1) {
		float height = scene.eye.y + to_world(place).y;
		if (abs(height) < 0.01 && to_world(side).y > 0.99) {
			answer = textureLod(mirror, inAt, 0.0);
		}
	}
	if (scene.sure != 0) {
		outColor = vec4(mix(vec3(0.35, 0.0, 0.0), vec3(1.0), answer.a), 1.0);
		return;
	}
	vec3 mirrored = answer.rgb + (1.0 - answer.a) * sky(around, to_world(reflect(way, normal)), 1.0);
	float grazing = pow(clamp(1.0 + dot(way, normal), 0.0, 1.0), 5.0);
	float strength = surface.a * mix(0.6, 1.0, grazing);
	// Metals color what they mirror.
	vec3 tint = mix(surface.rgb, vec3(1.0), 0.3 + 0.7 * grazing);
	outColor = vec4(color * (1.0 - strength) + mirrored * tint * strength, 1.0);
}
