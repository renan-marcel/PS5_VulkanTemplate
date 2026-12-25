#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (push_constant) uniform Settings {
	uvec4 side; // Points in a row.
} settings;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec2 outPlace;

void main()
{
	outPosition = inPosition;
	outNormal = inNormal;
	outPlace = vec2(gl_VertexIndex % settings.side.x, gl_VertexIndex / settings.side.x) / float(settings.side.x - 1);
	gl_Position = scene.projection * scene.view * vec4(inPosition, 1.0);
}
