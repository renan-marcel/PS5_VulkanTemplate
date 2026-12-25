#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inTangent;

layout (location = 0) out vec2 outPlace;
layout (location = 1) out vec3 outToLight;
layout (location = 2) out vec3 outToEye;

void main()
{
	gl_Position = scene.projection * scene.view * vec4(inPosition, 1.0);
	// The pictures grow along the tangent and along the other side of the wall.
	mat3 surface = transpose(mat3(inTangent, cross(inNormal, inTangent), inNormal));
	outPlace = (surface * inPosition).xy;
	outToLight = surface * (scene.light.xyz - inPosition);
	outToEye = surface * (scene.eye.xyz - inPosition);
}
