#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;
layout (location = 3) in uvec4 inJoints;
layout (location = 4) in vec4 inWeights;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outColor;

void main()
{
	mat4 place = skin(inJoints, inWeights);
	vec4 position = place * vec4(inPosition, 1.0);
	outPosition = position.xyz;
	outNormal = mat3(place) * inNormal;
	outColor = inColor;
	gl_Position = scene.projection * scene.view * position;
}
