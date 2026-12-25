#version 460
#extension GL_GOOGLE_include_directive : require
#include "tile.glsl"

layout (location = 0) out vec2 outAt;

void main()
{
	const vec2 corners[6] = vec2[](vec2(0, 0), vec2(1, 0), vec2(0, 1), vec2(0, 1), vec2(1, 0), vec2(1, 1));
	vec2 corner = corners[gl_VertexIndex];
	outAt = tile.middle + (corner - 0.5) * tile.span;
	gl_Position = vec4(mix(tile.area.xy, tile.area.zw, corner), 0.0, 1.0);
}
