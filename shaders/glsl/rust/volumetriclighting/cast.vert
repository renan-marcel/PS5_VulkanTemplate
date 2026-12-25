#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPosition;

void main()
{
	gl_Position = scene.from_world * vec4(inPosition, 1.0);
}
