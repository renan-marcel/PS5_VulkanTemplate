#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#include "../rays/compose.glsl"
#define LIT 2
#define HEAVEN 0
#define MAP 1
#include "../rays/lit.glsl"

// As it was, mixed with its neighbors, with other frames, and with both.
layout (set = 2, binding = 2) uniform sampler2D raw;
layout (set = 2, binding = 3) uniform sampler2D over_space;
layout (set = 2, binding = 4) uniform sampler2D over_time;
layout (set = 2, binding = 5) uniform sampler2D over_both;
layout (set = 2, binding = 6) uniform sampler2D reasons;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

// The first flag has all choices.
uint signal = room.flags.x & 3;       // 0 shadows, 1 open places, 2 mirrors
bool alone = (room.flags.x & 4) != 0;
bool why = (room.flags.x & 8) != 0;   // Show where the last frame was no help.
uint shown = room.flags.x >> 4;       // One of the four, or 4 for all.
bool clean = room.flags.w != 0;       // Only the first one has something.

int part = 0;

vec4 value_of(ivec2 pixel)
{
	bool filled = signal == 2;
	switch (clean ? 0 : part) {
	case 0: return fitting(raw, pixel, filled);
	case 1: return fitting(over_space, pixel, filled);
	case 2: return fitting(over_time, pixel, filled);
	default: return fitting(over_both, pixel, filled);
	}
}

vec3 shade(ivec2 pixel)
{
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	vec3 way = way_of(pixel, size);
	if (depth >= 1.0) {
		return alone ? vec3(0.0) : expose(signal == 2 ? heaven_at(way, 0.0) : sky(way) * DUSK);
	}
	if (why && part >= 2) {
		float reason = texelFetch(reasons, stands_for(pixel, size, textureSize(reasons, 0)), 0).r;
		if (reason >= 1.0) {
			return reason < 1.5 ? vec3(1, 0, 0) : reason < 2.5 ? vec3(0, 0, 1) : vec3(1, 1, 0);
		}
		return vec3(0.15) + vec3(0.0, 0.85, 0.0) * min(reason * 2.0, 1.0);
	}
	vec4 surface = texelFetch(colors, pixel, 0);
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	vec3 place = world_of(pixel, size, depth);
	bool shines = surface.a > 0.0;
	vec3 value = signal != 2 || shines ? value_of(pixel).rgb : vec3(0.0);
	if (alone) {
		return signal == 2 ? expose(value) : value.rrr;
	}
	if (signal == 2) {
		vec3 light = lit(place, normal, surface.rgb);
		return expose(shines ? with_mirrored(light, value, surface.rgb, surface.a, way, normal) : light);
	}
	float direct = signal == 0 ? value.r : open_at(place, normal);
	float open = signal == 1 ? value.r : 1.0;
	return expose(surface.rgb * (around(normal) * DUSK * open + lamp(place, normal) * direct));
}

void main()
{
	if (shown < 4) {
		part = int(shown);
		outColor = vec4(enlarged(inAt), 1.0);
		return;
	}
	vec2 at = inAt * 2.0;
	ivec2 quarter = min(ivec2(at), 1);
	part = quarter.x + quarter.y * 2;
	outColor = vec4(enlarged(at - vec2(quarter)), 1.0);
	if (any(lessThan(abs(inAt - 0.5), vec2(0.0008, 0.0014)))) {
		outColor = vec4(1.0);
	}
}
