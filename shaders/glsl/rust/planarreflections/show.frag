#version 450

layout (set = 1, binding = 0) uniform sampler2D picture;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

void main()
{
	outColor = textureLod(picture, inAt, 0.0);
}
