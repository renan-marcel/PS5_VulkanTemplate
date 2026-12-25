#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) out vec3 outWay;

void main()
{
	vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2) * 2.0 - 1.0;
	vec3 seen = vec3(corner / vec2(scene.projection[0][0], scene.projection[1][1]), -1.0);
	outWay = transpose(mat3(scene.view)) * seen;
	gl_Position = vec4(corner, 1.0, 1.0);
}
