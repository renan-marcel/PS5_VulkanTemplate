#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D colors;

layout (location = 0) in vec3 inNormal;
layout (location = 1) in vec2 inPlace;
layout (location = 2) in vec3 inColor;
layout (location = 3) in float inHeight;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 color = inColor * texture(colors, inPlace).rgb;
	// The floor does not mirror itself.
	if (inHeight < 0.001) {
		discard;
	}
	outColor = vec4(lit(color, normalize(inNormal)), 1.0);
}
