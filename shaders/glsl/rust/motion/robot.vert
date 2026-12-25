#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool CAST = false; // For the shadow map.

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;
layout (location = 3) in uvec4 inJoints;
layout (location = 4) in vec4 inWeights;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outColor;
layout (location = 3) out vec4 outNow;
layout (location = 4) out vec4 outBefore;

void main()
{
	mat4 now = scene.joints[inJoints.x] * inWeights.x + scene.joints[inJoints.y] * inWeights.y
		+ scene.joints[inJoints.z] * inWeights.z + scene.joints[inJoints.w] * inWeights.w;
	mat4 before = scene.joints_before[inJoints.x] * inWeights.x
		+ scene.joints_before[inJoints.y] * inWeights.y
		+ scene.joints_before[inJoints.z] * inWeights.z
		+ scene.joints_before[inJoints.w] * inWeights.w;
	vec4 place = now * vec4(inPosition, 1.0);
	outPosition = place.xyz;
	outNormal = mat3(now) * inNormal;
	outColor = inColor;
	outNow = scene.all * place;
	outBefore = scene.all_before * (before * vec4(inPosition, 1.0));
	gl_Position = CAST ? scene.map * place : scene.projection * scene.view * place;
}
