#version 450

layout (location = 0) out vec2 outAt;

void main()
{
	outAt = vec2((gl_VertexIndex << 1) & 2, gl_VertexIndex & 2);
	gl_Position = vec4(outAt * 2.0 - 1.0, 0.0, 1.0);
}
