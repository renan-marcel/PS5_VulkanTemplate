#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool MIRRORED = false;

layout (location = 0) out vec3 outWay;

void main()
{
	vec2 corner = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2) * 2.0 - 1.0;
	vec4 far = (MIRRORED ? scene.mirrored_back : scene.back) * vec4(corner, 1.0, 1.0);
	outWay = far.xyz / far.w - scene.eye.xyz * vec3(1.0, MIRRORED ? -1.0 : 1.0, 1.0);
	gl_Position = vec4(corner, 1.0, 1.0);
}
