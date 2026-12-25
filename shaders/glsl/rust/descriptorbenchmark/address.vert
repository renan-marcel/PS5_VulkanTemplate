#version 460
#extension GL_GOOGLE_include_directive : require
#extension GL_EXT_buffer_reference : require
#include "object.glsl"

layout (buffer_reference, std430, buffer_reference_align = 16) readonly buffer One {
	Object object;
};

layout (push_constant) uniform Draw {
	One one;
} draw;

void main()
{
	show(draw.one.object);
}
