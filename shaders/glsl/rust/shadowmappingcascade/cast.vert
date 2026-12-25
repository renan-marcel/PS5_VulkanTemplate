#version 450

layout (push_constant) uniform Settings {
	mat4 from_world;
} settings;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec2 inPlace;
layout (location = 2) in vec3 inKind;

layout (location = 0) out vec2 outPlace;
layout (location = 1) flat out float outKind;

void main()
{
	outPlace = inPlace;
	outKind = inKind.x;
	gl_Position = settings.from_world * vec4(inPosition, 1.0);
}
