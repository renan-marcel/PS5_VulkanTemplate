#version 460
#extension GL_GOOGLE_include_directive : require
#include "object.glsl"

// A set, a set with an offset, a push descriptor or a descriptor buffer.
layout (set = 0, binding = 0) uniform One {
	Object object;
} one;

void main()
{
	show(one.object);
}
