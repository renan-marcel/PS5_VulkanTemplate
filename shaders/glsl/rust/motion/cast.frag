#version 450
#extension GL_GOOGLE_include_directive : require

layout (set = 0, binding = 2) uniform sampler2DArray leaves;

layout (location = 2) in vec2 inPlace;
layout (location = 4) flat in float inKind;

void main()
{
	if (inKind >= 0.0 && texture(leaves, vec3(inPlace, inKind)).a < 0.5) {
		discard;
	}
}
