#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPlace;
layout (location = 1) in vec3 inNormal;
layout (location = 2) flat in vec3 inColor;

layout (location = 0) out vec4 outColor;

void main()
{
	outColor = vec4(outside(inColor, normalize(inNormal), inPlace, 0.0), 1.0);
}
