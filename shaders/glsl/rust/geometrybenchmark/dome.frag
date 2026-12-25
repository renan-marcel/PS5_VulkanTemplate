#version 460

layout (location = 0) in vec2 inAt;
layout (location = 1) flat in vec3 inColor;
layout (location = 0) out vec4 outColor;

void main()
{
	vec3 normal = normalize(vec3(inAt.x * 0.5, 0.6, inAt.y * 0.5));
	float light = 0.3 + 0.7 * max(dot(normal, normalize(vec3(0.4, 0.8, 0.45))), 0.0);
	outColor = vec4(inColor * light, 1.0);
}
