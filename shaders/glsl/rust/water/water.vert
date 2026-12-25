#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "waves.glsl"

layout (location = 0) in vec3 inPosition;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec2 outPlace;

void main()
{
	outPlace = inPosition.xz;
	outPosition = inPosition + waves(inPosition.xz, 5).offset;
	gl_Position = scene.projection * scene.view * vec4(outPosition, 1.0);
}
