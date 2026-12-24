#version 450
layout (location = 0) in vec2 inWave;
layout (location = 0) out vec4 outColor;

void main()
{
	outColor = vec4(inWave, 1.0, 1.0);
}
