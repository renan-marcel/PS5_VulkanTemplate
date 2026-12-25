#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) out vec3 outWay;

void main()
{
	vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2) * 2.0 - 1.0;
	vec4 seen = vec4((corner + scene.projection[2].xy) / vec2(scene.projection[0][0], scene.projection[1][1]), -1.0, 0.0);
	outWay = seen.xyz * mat3(scene.view);
	gl_Position = vec4(corner, 1.0, 1.0);
}
