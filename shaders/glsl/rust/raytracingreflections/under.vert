#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;

layout (location = 0) out vec3 outPlace;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outColor;

// The world as the floor shows it.
void main()
{
	outPlace = inPosition;
	outNormal = inNormal;
	outColor = inColor;
	gl_Position = room.projection * room.view * vec4(inPosition * vec3(1.0, -1.0, 1.0), 1.0);
}
