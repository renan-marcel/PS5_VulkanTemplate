#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D mirror;
layout (set = 1, binding = 1) uniform sampler2D under;
layout (set = 1, binding = 2) uniform sampler2D depths;

layout (location = 0) in vec2 inAt;
layout (location = 1) flat in int inWhich;

layout (location = 0) out vec4 outColor;

void main()
{
	vec2 edge = min(inAt, 1.0 - inAt) * vec2(16.0, 9.0);
	if (min(edge.x, edge.y) < 0.08) {
		outColor = vec4(1.0);
		return;
	}
	float away = scene.lens.w / (textureLod(depths, inAt, 0.0).r + scene.lens.z);
	vec3 color = inWhich == 0 ? textureLod(mirror, inAt, 0.0).rgb
		: inWhich == 1 ? textureLod(under, inAt, 0.0).rgb : vec3(exp(-away * 0.06));
	outColor = vec4(color, 1.0);
}
