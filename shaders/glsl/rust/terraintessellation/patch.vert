#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

// Four corners for each patch.
void main()
{
	int count = int(scene.patches), number = gl_VertexIndex / 4;
	const ivec2 corners[4] = ivec2[](ivec2(0, 0), ivec2(1, 0), ivec2(1, 1), ivec2(0, 1));
	ivec2 at = ivec2(number % count, number / count) + corners[gl_VertexIndex % 4];
	vec2 place = (vec2(at) / scene.patches - 0.5) * scene.side;
	gl_Position = vec4(place.x, 0.0, place.y, 1.0);
}
