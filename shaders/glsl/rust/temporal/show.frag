#version 450

layout (set = 0, binding = 0) uniform sampler2D colors;
layout (set = 0, binding = 1) uniform sampler2D motions;
layout (set = 0, binding = 2) uniform sampler2D whole;   // Made of many frames.

layout (push_constant) uniform Settings {
	uint what;     // 0 this frame, 1 the picture of many frames, 2 the ways.
	float sharp;   // From 0 to 1.
} settings;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 color;
	if (settings.what == 1) {
		ivec2 most = textureSize(whole, 0) - 1, pixel = min(ivec2(gl_FragCoord.xy), most);
		color = texelFetch(whole, pixel, 0).rgb;
		// Away from the four around it, but not past any of them.
		vec3 a = texelFetch(whole, max(pixel - ivec2(1, 0), 0), 0).rgb;
		vec3 b = texelFetch(whole, min(pixel + ivec2(1, 0), most), 0).rgb;
		vec3 c = texelFetch(whole, max(pixel - ivec2(0, 1), 0), 0).rgb;
		vec3 d = texelFetch(whole, min(pixel + ivec2(0, 1), most), 0).rgb;
		vec3 low = min(color, min(min(a, b), min(c, d)));
		vec3 high = max(color, max(max(a, b), max(c, d)));
		color = clamp(color + settings.sharp * (color - (a + b + c + d) * 0.25), low, high);
	} else {
		color = textureLod(colors, inAt, 0.0).rgb;
		if (settings.what == 2) {
			// Red to the right, green down, in twentieths of a pixel of 1080 lines.
			vec2 motion = textureLod(motions, inAt, 0.0).xy;
			color = vec3(0.5 + motion * vec2(1920.0, 1080.0) / 40.0, 0.5) * (0.35 + 0.65 * color.g);
		}
	}
	outColor = vec4(color, 1.0);
}
