#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool MIRRORED = false;

layout (push_constant) uniform Settings {
	mat4 place;
} settings;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outColor;

void main()
{
	vec4 position = settings.place * vec4(inPosition, 1.0);
	outPosition = position.xyz;
	outNormal = mat3(settings.place) * inNormal;
	outColor = inColor;
	gl_Position = scene.projection * (MIRRORED ? scene.mirrored : scene.view) * position;
}
