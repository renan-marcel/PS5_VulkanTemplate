#version 460

// The pipelines differ by it.
layout (constant_id = 0) const uint FRAMED = 0;

layout (location = 0) in vec3 inNormal;
layout (location = 1) in vec3 inColor;
layout (location = 2) in vec2 inAt;
layout (location = 0) out vec4 outColor;

void main()
{
	float light = 0.35 + 0.65 * max(dot(normalize(inNormal), normalize(vec3(0.4, 0.8, 0.45))), 0.0);
	vec3 color = inColor;
	if (FRAMED != 0 && max(abs(inAt.x), abs(inAt.y)) > 0.8) {
		color *= 0.45;
	}
	outColor = vec4(color * light, 1.0);
}
