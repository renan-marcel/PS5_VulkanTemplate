#version 450
#extension GL_GOOGLE_include_directive : require
#include "../ssao/lens.glsl"

// Follow what each surface mirrors through the picture itself.
layout (set = 0, binding = 0) uniform sampler2D colors;
layout (set = 0, binding = 1) uniform sampler2D normals;
layout (set = 0, binding = 2) uniform sampler2D depths;
// The last number is how much a surface shines.
layout (set = 0, binding = 3) uniform sampler2D surfaces;

layout (push_constant) uniform Settings {
	vec4 lens;
	float reach; // The longest ray.
	float thick; // Everything is this deep behind what the camera sees.
	uint steps;
	float near;
} settings;

layout (location = 0) in vec2 inAt;

// The color, already multiplied by the last number, which is how sure it is.
layout (location = 0) out vec4 outColor;

// How far the surface at this place of the picture is.
float away_at(vec2 at, ivec2 size)
{
	ivec2 pixel = clamp(ivec2(at * vec2(size)), ivec2(0), size - 1);
	return settings.lens.w / (texelFetch(depths, pixel, 0).r + settings.lens.z);
}

void main()
{
	outColor = vec4(0.0);
	ivec2 size = textureSize(depths, 0);
	// Rounding must be that of the passes that read this image.
	ivec2 small = ivec2(round(gl_FragCoord.xy / inAt));
	ivec2 pixel = stands_for(ivec2(gl_FragCoord.xy), small, size);
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0 || texelFetch(surfaces, pixel, 0).a <= 0.0) {
		return;
	}
	vec3 place = place_of((vec2(pixel) + 0.5) / vec2(size), depth, settings.lens);
	vec4 folded = texelFetch(normals, pixel, 0);
	vec3 way = reflect(normalize(place), unfold(folded.zw));
	// Not into the surface, where the bumps may send it.
	vec3 side = unfold(folded.xy);
	way = normalize(way + side * max(0.02 - dot(way, side), 0.0));
	vec3 from = place + side * (0.004 - 0.0015 * place.z);

	// The end, in front of the camera.
	float reach = settings.reach;
	if (way.z > 0.0) {
		reach = min(reach, max(-settings.near - from.z, 0.0) * 0.99 / way.z);
	}
	vec3 to = from + way * reach;
	if (from.z > -settings.near || reach <= 0.0) {
		return;
	}
	vec2 start = at_of(from, settings.lens);
	vec2 line = at_of(to, settings.lens) - start;
	// Up to the border of the picture.
	vec2 border = mix(-start, 1.0 - start, greaterThan(line, vec2(0.0)));
	vec2 share = border / mix(vec2(-1e-6), line, greaterThan(abs(line), vec2(1e-6)));
	share = mix(vec2(1.0), share, greaterThan(abs(line), vec2(1e-6)));
	float last = clamp(min(share.x, share.y), 0.0, 1.0);
	// One over the distance changes evenly over the picture.
	vec2 ends = -1.0 / vec2(from.z, to.z);

	float pixels = length(line * last * vec2(size));
	uint count = clamp(uint(ceil(pixels / 2.0)), 1u, settings.steps);
	// Neighbours start in other places, or all steps would show as lines.
	float early = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
	float before = 0.0;
	float away_before = 1.0 / ends.x;
	for (uint i = 1; i <= count; i++) {
		float now = last * min((float(i) - early * 0.9) / float(count), 1.0);
		float away = 1.0 / mix(ends.x, ends.y, now);
		float seen = away_at(start + line * now, size);
		if (max(away, away_before) >= seen && min(away, away_before) <= seen + settings.thick) {
			// It went behind something: find where.
			float low = before, high = now;
			for (uint j = 0; j < 8; j++) {
				float middle = (low + high) * 0.5;
				bool behind = 1.0 / mix(ends.x, ends.y, middle) >= away_at(start + line * middle, size);
				low = behind ? low : middle;
				high = behind ? middle : high;
			}
			vec2 at = start + line * high;
			float over = 1.0 / mix(ends.x, ends.y, high) - away_at(at, size);
			ivec2 there = clamp(ivec2(at * vec2(size)), ivec2(0), size - 1);
			vec3 other = unfold(texelFetch(normals, there, 0).xy);
			// It must arrive at the side that the camera sees.
			if (over >= 0.0 && over <= settings.thick && dot(other, way) < 0.0) {
				vec2 rim = min(at, 1.0 - at);
				float sure = smoothstep(0.0, 0.08, min(rim.x, rim.y));
				vec3 hit = place_of(at, texelFetch(depths, there, 0).r, settings.lens);
				sure *= 1.0 - smoothstep(0.8, 1.0, distance(hit, from) / settings.reach);
				outColor = vec4(textureLod(colors, at, 0.0).rgb * sure, sure);
				return;
			}
		}
		before = now;
		away_before = away;
	}
}
