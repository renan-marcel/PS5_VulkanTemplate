#version 450

layout (set = 0, binding = 1) uniform sampler2DArray leaves;

layout (location = 0) in vec2 inPlace;
layout (location = 1) flat in float inKind;

void main()
{
	// Leaves are pictures with holes.
	if (inKind >= 0.0 && texture(leaves, vec3(inPlace, inKind)).a < 0.5) {
		discard;
	}
}
