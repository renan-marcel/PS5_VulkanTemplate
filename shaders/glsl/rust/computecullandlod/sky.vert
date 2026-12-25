#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) out vec3 outWay;

void main()
{
	vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2) * 2.0 - 1.0;
	vec4 far = scene.back * vec4(corner, 1.0, 1.0);
	outWay = far.xyz / far.w - scene.eye.xyz;
	gl_Position = vec4(corner, 1.0, 1.0);
}
