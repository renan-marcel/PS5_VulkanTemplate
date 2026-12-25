#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) in vec3 inKind;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec2 outPlace;
layout (location = 3) out vec3 outColor;
layout (location = 4) flat out float outKind;
layout (location = 5) out float outDepth;

void main()
{
	outPosition = inPosition;
	outNormal = inNormal;
	outPlace = inPlace;
	outColor = inColor;
	outKind = inKind.x;
	vec4 seen = scene.view * vec4(inPosition, 1.0);
	outDepth = -seen.z;
	gl_Position = scene.projection * seen;
}
