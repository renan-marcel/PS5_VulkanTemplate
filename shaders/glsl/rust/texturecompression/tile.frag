#version 460
#extension GL_GOOGLE_include_directive : require
#include "tile.glsl"

layout (binding = 0) uniform sampler2D own;
layout (binding = 1) uniform sampler2D original;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

const uint ALPHA = 1, VALUE = 2, NORMALS = 3, LIGHT = 4;

vec3 normal(vec2 way)
{
	way = way * 2.0 - 1.0;
	return normalize(vec3(way, sqrt(max(1.0 - dot(way, way), 0.0))));
}

vec3 look(vec4 color)
{
	if (tile.kind == ALPHA) {
		// Squares show through it.
		ivec2 square = ivec2(floor(gl_FragCoord.xy / 24.0));
		return mix(vec3(((square.x + square.y) & 1) == 0 ? 0.55 : 0.8), color.rgb, color.a);
	}
	if (tile.kind == VALUE) {
		return color.rrr;
	}
	if (tile.kind == NORMALS) {
		vec3 light = normalize(vec3(-0.5, -0.6, 0.62));
		return vec3(0.08, 0.1, 0.14) + vec3(0.75, 0.78, 0.85) * max(dot(normal(color.xy), light), 0.0);
	}
	if (tile.kind == LIGHT) {
		return pow(1.0 - exp(-color.rgb * exp2(tile.exposure)), vec3(1.0 / 2.2));
	}
	return color.rgb;
}

void main()
{
	if (any(lessThan(inAt, vec2(0.0))) || any(greaterThan(inAt, vec2(1.0)))) {
		outColor = vec4(0.05, 0.06, 0.09, 1.0);
		return;
	}
	vec4 color = textureLod(own, inAt, tile.level);
	if (tile.way == 0) {
		outColor = vec4(look(color), 1.0);
		return;
	}
	vec4 right = textureLod(original, inAt, tile.level);
	vec3 apart = abs(color - right).rgb * 8.0;
	if (tile.kind == ALPHA) {
		// White where only the alpha differs.
		apart = max(apart, vec3(abs(color.a - right.a) * 8.0));
	} else if (tile.kind == VALUE) {
		apart = apart.rrr;
	} else if (tile.kind == NORMALS) {
		// Red to white: up to 8 degrees.
		float angle = degrees(acos(clamp(dot(normal(color.xy), normal(right.xy)), -1.0, 1.0)));
		apart = clamp(angle / 8.0 * vec3(3.0, 1.5, 1.0) - vec3(0.0, 0.5, 0.6), 0.0, 1.0);
	} else if (tile.kind == LIGHT) {
		apart = abs(log2((color.rgb + 0.01) / (right.rgb + 0.01))) * 4.0;
	}
	outColor = vec4(apart, 1.0);
}
