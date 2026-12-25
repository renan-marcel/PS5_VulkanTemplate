#version 450

layout (set = 0, binding = 0) uniform sampler2D lights;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

// What is brighter than white, at a fourth of the size.
void main()
{
	vec2 pixel = 1.0 / vec2(textureSize(lights, 0));
	vec3 sum = vec3(0.0);
	float weights = 0.0;
	for (int i = 0; i < 16; i++) {
		vec2 at = inAt + (vec2(i % 4, i / 4) - 1.5) * pixel;
		vec3 color = min(textureLod(lights, at, 0.0).rgb, 16.0);
		// One very bright pixel must not make a ball that flickers.
		float weight = 1.0 / (1.0 + max(color.r, max(color.g, color.b)));
		sum += color * weight;
		weights += weight;
	}
	vec3 color = sum / weights;
	float most = max(color.r, max(color.g, color.b));
	outColor = vec4(color * clamp((most - 0.9) / max(most, 1e-4), 0.0, 1.0), 1.0);
}
