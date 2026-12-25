#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"

layout (set = 2, binding = 0) uniform sampler2D picture;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

// The sum has amounts of light. Only their mean becomes a color.
void main()
{
	outColor = vec4(expose(texelFetch(picture, ivec2(inAt * vec2(textureSize(picture, 0))), 0).rgb), 1.0);
}
