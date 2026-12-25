#version 460

layout (location = 0) flat out uint outObject;

void main()
{
	// Later stages make the dome.
	outObject = gl_VertexIndex;
	gl_Position = vec4(0.0, 0.0, 0.0, 1.0);
}
