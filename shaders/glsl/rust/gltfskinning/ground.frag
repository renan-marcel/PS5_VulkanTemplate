#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"

layout (location = 0) in vec3 inPosition;

layout (location = 0) out vec4 outColor;

void main()
{
	// The robot stays, and tiles of half a meter pass below it.
	vec2 at = (inPosition.xz + vec2(0.0, scene.walked)) * 2.0;
	vec2 width = fwidth(at);
	vec2 edge = abs(fract(at - 0.5) - 0.5);
	vec2 line = 1.0 - smoothstep(vec2(0.015), vec2(0.015) + width * 1.5, edge);
	// Lines thinner than a pixel become a tone.
	line = mix(line, vec2(0.03), clamp(width * 1.5, 0.0, 1.0));
	ivec2 tile = ivec2(floor(at));
	float tone = (tile.x + tile.y & 1) == 0 ? 0.44 : 0.50;
	tone = mix(tone, 0.47, clamp(max(width.x, width.y) * 1.5, 0.0, 1.0));
	vec3 color = vec3(tone) * vec3(0.92, 0.97, 1.06);
	color = mix(color, vec3(0.20, 0.22, 0.26), max(line.x, line.y));
	color = shade(inPosition, vec3(0.0, 1.0, 0.0), color, 0.0);
	float away = length(inPosition.xz);
	outColor = vec4(mix(color, scene.background.rgb, smoothstep(5.0, 24.0, away)), 1.0);
}
