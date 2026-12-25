#version 460
#extension GL_GOOGLE_include_directive : require
#include "dome.glsl"

layout (quads, equal_spacing, ccw) in;
layout (location = 0) patch in uint inObject;
layout (location = 0) out vec2 outAt;
layout (location = 1) flat out vec3 outColor;

void main()
{
	uint cells = uint(gl_TessLevelOuter[0] + 0.5);
	// The exact corner, as in the other ways.
	outAt = corner(uvec2(gl_TessCoord.xy * float(cells) + 0.5), cells);
	outColor = objects[inObject].color.rgb;
	gl_Position = place(objects[inObject].ball, outAt);
}
