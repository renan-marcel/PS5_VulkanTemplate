#version 460

layout (binding = 0) uniform sampler2D picture;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

void main()
{
	outColor = vec4(textureLod(picture, inAt, 0.0).rgb, 1.0);
}
