#version 460
#extension GL_GOOGLE_include_directive : require
#extension GL_EXT_nonuniform_qualifier : require
#include "frame.glsl"

layout (set = 0, binding = 0) uniform sampler2D tiles[64];

void main()
{
	paint(texture(tiles[nonuniformEXT(inTile)], inAt * 0.5 + 0.5).rgb);
}
