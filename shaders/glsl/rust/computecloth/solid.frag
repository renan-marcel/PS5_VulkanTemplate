#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/outdoor.glsl"

layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 normal = normalize(inNormal);
	vec3 color = inColor;
	bool ground = inPosition.y < 0.001;
	if (ground) {
		// Slabs of a meter.
		vec2 width = fwidth(inPosition.xz);
		vec2 edge = abs(fract(inPosition.xz - 0.5) - 0.5);
		vec2 line = mix(1.0 - smoothstep(vec2(0.006), vec2(0.006) + width * 1.5, edge), vec2(0.015), clamp(width * 3.0, 0.0, 1.0));
		color *= 1.0 - 0.45 * max(line.x, line.y);
	}
	float free = sun_reaches(map, scene.map, scene.texel, inPosition, normal);
	vec3 eye = normalize(scene.eye.xyz - inPosition);
	color = outdoor(color, normal, eye, normalize(scene.light.xyz), free, ground ? 0.0 : 0.45);
	outColor = vec4(mix(color, scene.background.rgb, smoothstep(8.0, 34.0, length(inPosition.xz))), 1.0);
}
