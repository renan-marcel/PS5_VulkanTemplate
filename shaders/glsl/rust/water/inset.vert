#version 450

layout (location = 0) out vec2 outAt;
layout (location = 1) flat out int outWhich;

// Three small pictures side by side.
void main()
{
	const vec2 corners[6] = vec2[](vec2(0, 0), vec2(1, 0), vec2(1, 1), vec2(0, 0), vec2(1, 1), vec2(0, 1));
	outAt = corners[gl_VertexIndex];
	outWhich = gl_InstanceIndex;
	vec2 from = vec2(0.03 + 0.32 * float(gl_InstanceIndex), 0.67);
	gl_Position = vec4((from + outAt * 0.30) * 2.0 - 1.0, 0.0, 1.0);
}
