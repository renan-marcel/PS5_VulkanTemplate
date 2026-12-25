#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D depths;
layout (set = 1, binding = 3) uniform sampler2D air;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

// The small image at this pixel, from points that are as far away.
vec4 air_at(float away, ivec2 size)
{
	ivec2 small = textureSize(air, 0);
	vec2 at = inAt * vec2(small) - 0.5;
	ivec2 corner = ivec2(floor(at));
	vec2 part = at - vec2(corner);
	vec4 sum = vec4(0.0);
	float weights = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 step = ivec2(i & 1, i >> 1);
		ivec2 other = clamp(corner + step, ivec2(0), small - 1);
		float there = away_of(texelFetch(depths, stands_for(other, small, size), 0).r);
		vec2 close = mix(1.0 - part, part, vec2(step));
		// Even if none is, the closest one counts most.
		float weight = (close.x * close.y + 0.01) / (0.02 + abs(there - away) / away);
		sum += texelFetch(air, other, 0) * weight;
		weights += weight;
	}
	return sum / weights;
}

void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	vec3 color = vec3(0.80, 0.88, 0.98);
	if (depth < 1.0) {
		vec3 place = scene.eye.xyz + to_world(place_of(inAt, depth, scene.lens));
		vec4 folded = texelFetch(normals, pixel, 0);
		vec3 side = to_world(unfold(folded.xy)), normal = to_world(unfold(folded.zw));
		float free = sun_reaches(map, scene.from_world, scene.texel, place, side);
		float sun = max(dot(normal, scene.light.xyz), 0.0) * step(0.0, dot(side, scene.light.xyz)) * free;
		vec3 around = mix(vec3(0.20, 0.175, 0.16), vec3(0.24, 0.27, 0.33), normal.y * 0.5 + 0.5);
		color = texelFetch(colors, pixel, 0).rgb * (around + sun * vec3(1.55, 1.35, 1.05));
	}
	if (scene.on != 0) {
		vec4 found = air_at(away_of(depth), size);
		color = (scene.alone != 0 ? vec3(0.0) : color * found.a) + found.rgb;
	}
	outColor = vec4(color, 1.0);
}
