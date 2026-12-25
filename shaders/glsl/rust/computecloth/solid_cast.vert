#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (push_constant) uniform Settings {
	mat4 place;
} settings;

layout (location = 0) in vec3 inPosition;

void main()
{
	gl_Position = scene.map * (settings.place * vec4(inPosition, 1.0));
}
