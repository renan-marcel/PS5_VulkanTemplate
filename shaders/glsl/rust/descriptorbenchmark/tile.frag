#version 460
#extension GL_GOOGLE_include_directive : require
#include "frame.glsl"

layout (set = 0, binding = 0) uniform sampler2D tile;

void main()
{
	paint(texture(tile, inAt * 0.5 + 0.5).rgb);
}
