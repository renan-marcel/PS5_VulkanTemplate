#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;

layout (location = 0) out vec3 outNormal;
layout (location = 1) out vec2 outPlace;
layout (location = 2) out vec3 outColor;
layout (location = 3) out float outHeight;

void main()
{
	outNormal = inNormal;
	outPlace = inPlace;
	outColor = inColor;
	outHeight = inPosition.y;
	gl_Position = scene.projection * scene.under * vec4(inPosition, 1.0);
}
