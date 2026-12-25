#version 460
#extension GL_GOOGLE_include_directive : require
#include "object.glsl"

layout (set = 0, binding = 0, std430) readonly buffer All {
	Object objects[];
} all;

layout (push_constant) uniform Draw {
	uint object;
} draw;

void main()
{
	show(all.objects[draw.object]);
}
