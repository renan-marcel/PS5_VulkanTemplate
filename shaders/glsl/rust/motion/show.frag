#version 450
#extension GL_GOOGLE_include_directive : require
#include "history.glsl"

layout (set = 0, binding = 0) uniform sampler2D colors;
layout (set = 0, binding = 1) uniform sampler2D motions;
layout (set = 0, binding = 2) uniform sampler2D ways;    // How far everything was.
layout (set = 0, binding = 3) uniform sampler2D last_colors;
layout (set = 0, binding = 4) uniform sampler2D last_depths;

layout (push_constant) uniform Settings {
	vec4 lens;
	vec2 shift;   // From this frame to the last one, in pixels.
	uint what;    // 0 this frame, 1 the last one moved, 2 not moved, 3 the ways.
	uint valid;   // There is a last frame.
} settings;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

void main()
{
	ivec2 size = textureSize(colors, 0);
	ivec2 pixel = min(ivec2(inAt * vec2(size)), size - 1);
	vec3 color = texelFetch(colors, pixel, 0).rgb;
	vec2 motion = texelFetch(motions, pixel, 0).xy;
	vec2 at = (vec2(pixel) + 0.5) / vec2(size);
	vec2 before = at + motion;
	if (settings.what == 1) {
		bool there = settings.valid != 0
			&& known(last_depths, before, texelFetch(ways, pixel, 0).r, settings.shift, settings.lens);
		// Nothing is known here.
		color = there ? textureLod(last_colors, before + settings.shift / vec2(size), 0.0).rgb : vec3(1.0, 0.0, 1.0);
	} else if (settings.what == 2) {
		color = settings.valid != 0 ? textureLod(last_colors, at + settings.shift / vec2(size), 0.0).rgb : vec3(1.0, 0.0, 1.0);
	} else if (settings.what == 3) {
		// Red to the right, green down, in twentieths of a pixel of 1080 lines.
		color = vec3(0.5 + motion * vec2(1920.0, 1080.0) / 40.0, 0.5) * (0.35 + 0.65 * color.g);
	}
	outColor = vec4(color, 1.0);
}
