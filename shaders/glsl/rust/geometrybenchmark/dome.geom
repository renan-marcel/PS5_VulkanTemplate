#version 460
#extension GL_GOOGLE_include_directive : require
#include "dome.glsl"

// Leave out what the camera does not see, and use fewer cells far away.
layout (constant_id = 0) const uint ADAPT = 0;

// Each invocation makes one row of cells.
layout (points, invocations = 8) in;
layout (triangle_strip, max_vertices = 18) out;
layout (location = 0) flat in uint inObject[];
layout (location = 0) out vec2 outAt;
layout (location = 1) flat out vec3 outColor;

void main()
{
	Object object = objects[inObject[0]];
	uint lod = ADAPT != 0 ? choose(object.ball) : 0;
	uint cells = lod < LODS ? CELLS[lod] : 0;
	uint row = gl_InvocationID;
	if (row >= cells) {
		return;
	}
	for (uint i = 0; i < (cells + 1) * 2; i++) {
		outAt = corner(uvec2(i >> 1, row + (i & 1)), cells);
		outColor = object.color.rgb;
		gl_Position = place(object.ball, outAt);
		EmitVertex();
	}
}
