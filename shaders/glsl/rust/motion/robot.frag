#version 450
#extension GL_GOOGLE_include_directive : require
#include "surface.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;
layout (location = 3) in vec4 inNow;
layout (location = 4) in vec4 inBefore;

void main()
{
	outColor = vec4(shade(inPosition, normalize(inNormal), inColor, 0.35), 1.0);
	moved(inNow, inBefore);
}
