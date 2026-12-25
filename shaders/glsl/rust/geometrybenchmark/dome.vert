#version 460
#extension GL_GOOGLE_include_directive : require
#include "dome.glsl"

layout (location = 0) in uint inObject;
layout (location = 0) out vec2 outAt;
layout (location = 1) flat out vec3 outColor;

void main()
{
	// The index has the level, the row and the column.
	uvec2 cell = uvec2(gl_VertexIndex & 15, gl_VertexIndex >> 4 & 15);
	outAt = corner(cell, CELLS[gl_VertexIndex >> 8]);
	outColor = objects[inObject].color.rgb;
	gl_Position = place(objects[inObject].ball, outAt);
}
