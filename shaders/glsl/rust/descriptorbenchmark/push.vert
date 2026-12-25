#version 460
#extension GL_GOOGLE_include_directive : require
#include "object.glsl"

layout (push_constant) uniform One {
	Object object;
} one;

void main()
{
	show(one.object);
}
