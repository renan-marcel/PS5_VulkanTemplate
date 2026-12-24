#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/outdoor.glsl"

layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;

layout (location = 0) out vec4 outColor;

// A sun over waves, with soft edges of about a pixel.
vec3 painted(vec2 at)
{
	at.x *= 1.6;
	float width = length(fwidth(at));
	const vec3 night = vec3(0.09, 0.16, 0.36), gold = vec3(0.96, 0.66, 0.16), sea = vec3(0.10, 0.52, 0.56), foam = vec3(0.93, 0.94, 0.90);
	vec3 color = night;
	vec2 way = at - vec2(0.80, 0.52);
	float away = length(way);
	float ray = abs(fract(atan(way.y, way.x) * 16.0 / 6.2831853) - 0.5) * 6.2831853 / 16.0 * away;
	if (away > 0.25 && away < 0.36) {
		color = mix(color, gold, 1.0 - smoothstep(0.016, 0.016 + width, ray));
	}
	color = mix(color, gold, 1.0 - smoothstep(0.20, 0.20 + width, away));
	float wave = 0.24 + 0.035 * sin(at.x * 15.707963);
	color = mix(color, foam, 1.0 - smoothstep(wave + 0.035, wave + 0.035 + width, at.y));
	color = mix(color, sea, 1.0 - smoothstep(wave, wave + width, at.y));
	return color;
}

void main()
{
	vec3 normal = normalize(inNormal);
	vec3 eye = normalize(scene.eye.xyz - inPosition);
	vec3 light = normalize(scene.light.xyz);
	// Cloth has two sides.
	if (dot(normal, eye) < 0.0) {
		normal = -normal;
	}
	bool behind = dot(normal, light) < 0.0;
	float free = sun_reaches(map, scene.map, scene.texel, inPosition, behind ? -normal : normal);
	vec3 color = painted(inPlace);
	vec3 seen = outdoor(color, normal, eye, light, free, 0.05);
	if (behind) {
		// Some light comes through.
		seen += color * color * SUN * free * -dot(normal, light) * 0.65;
	}
	outColor = vec4(seen, 1.0);
}
