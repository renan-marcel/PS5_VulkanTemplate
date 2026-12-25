#version 450

layout (constant_id = 0) const bool DOWN = false;

layout (set = 0, binding = 0) uniform sampler2D from;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

void main()
{
	vec2 step = (DOWN ? vec2(0.0, 1.0) : vec2(1.0, 0.0)) / vec2(textureSize(from, 0));
	vec3 sum = vec3(0.0);
	float weights = 0.0;
	// Each read is between two pixels.
	for (int i = -10; i <= 10; i++) {
		float away = float(i) * 2.0 + (i < 0 ? 0.5 : i > 0 ? -0.5 : 0.0);
		float weight = exp(-away * away / 110.0) + 0.6 * exp(-away * away / 12.0);
		sum += textureLod(from, inAt + step * away, 0.0).rgb * weight;
		weights += weight;
	}
	outColor = vec4(sum / weights, 1.0);
}
