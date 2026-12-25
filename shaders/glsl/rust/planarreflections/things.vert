#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool MIRRORED = false;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec2 outPlace;
layout (location = 3) out vec3 outColor;

void main()
{
	outPosition = inPosition;
	outNormal = inNormal;
	outPlace = inPlace;
	outColor = inColor;
	mat4 view = MIRRORED ? scene.mirrored : scene.view;
	gl_Position = scene.projection * view * vec4(inPosition, 1.0);
}
