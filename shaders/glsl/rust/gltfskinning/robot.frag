#version 450
#extension GL_GOOGLE_include_directive : require
#include "light.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;

layout (location = 0) out vec4 outColor;

void main()
{
	// Only the eyes are this blue, and they need no light.
	vec3 color = inColor;
	if (inColor.b < 0.95) {
		color = shade(inPosition, normalize(inNormal), inColor, 0.35);
	}
	outColor = vec4(color, 1.0);
}
