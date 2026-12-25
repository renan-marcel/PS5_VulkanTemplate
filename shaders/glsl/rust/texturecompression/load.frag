#version 460

// Many reads of one texture, to compare how long the GPU needs for each format.
layout (binding = 0) uniform sampler2D own;

layout (location = 0) in vec2 inUV;
layout (location = 0) out vec4 outColor;

void main()
{
	vec4 sum = vec4(0.0);
	for (int i = 0; i < 16; i++) {
		// Close enough for some help from the caches, as on a surface.
		vec2 at = inUV * 4.0 + vec2(i & 3, i >> 2) * 0.037;
		sum += textureLod(own, fract(at), 0.0);
	}
	outColor = clamp(sum / 16.0, 0.0, 1.0);
}
