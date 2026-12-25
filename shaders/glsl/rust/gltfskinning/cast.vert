#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in uvec4 inJoints;
layout (location = 2) in vec4 inWeights;

void main()
{
	gl_Position = scene.map * (skin(inJoints, inWeights) * vec4(inPosition, 1.0));
}
