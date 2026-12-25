#version 450
#extension GL_GOOGLE_include_directive : require
#include "images.glsl"
#include "more.glsl"

layout (set = 3, binding = 0) uniform sampler2D whole; // Made of many frames.
layout (set = 3, binding = 1) uniform sampler2D glow;

layout (location = 0) out vec4 outColor;

void main()
{
	ivec2 most = textureSize(whole, 0) - 1, pixel = min(ivec2(gl_FragCoord.xy), most);
	vec3 color = texelFetch(whole, pixel, 0).rgb;
	float depth = textureLod(depths, inAt, 0.0).r;
	switch (scene.shown) {
	case 0u: {
		// Away from the four around it, but not past any of them.
		vec3 a = texelFetch(whole, max(pixel - ivec2(1, 0), 0), 0).rgb;
		vec3 b = texelFetch(whole, min(pixel + ivec2(1, 0), most), 0).rgb;
		vec3 c = texelFetch(whole, max(pixel - ivec2(0, 1), 0), 0).rgb;
		vec3 d = texelFetch(whole, min(pixel + ivec2(0, 1), most), 0).rgb;
		vec3 low = min(color, min(min(a, b), min(c, d)));
		vec3 high = max(color, max(max(a, b), max(c, d)));
		color = clamp(color + scene.sharp * (color - (a + b + c + d) * 0.25), low, high);
		if ((scene.effects & GLOW) != 0) {
			vec3 more = 1.0 - exp(-textureLod(glow, inAt, 0.0).rgb * 0.75);
			color = 1.0 - (1.0 - color) * (1.0 - more);
		}
		break;
	}
	case 1u:
		color = textureLod(colors, inAt, 0.0).rgb;
		break;
	case 2u:
		color = depth < 1.0 ? to_world(unfold(textureLod(normals, inAt, 0.0).zw)) * 0.5 + 0.5 : vec3(0.0);
		break;
	case 3u:
		color = vec3(1.0 / (1.0 + away_of(depth, scene.lens) * 0.12));
		break;
	case 4u:
		// Red to the right, green down, in twentieths of a pixel of 1080 lines.
		color = vec3(0.5 + textureLod(motions, inAt, 0.0).xy * vec2(1920.0, 1080.0) / 40.0, 0.5);
		break;
	case 5u:
		color = textureLod(occlusion, inAt, 0.0).rrr;
		break;
	case 6u:
		color = 1.0 - exp(-textureLod(mirrored, inAt, 0.0).rgb * 1.35);
		break;
	case 7u:
		color = 1.0 - exp(-textureLod(air, inAt, 0.0).rgb * 1.35);
		break;
	default:
		color = 1.0 - exp(-textureLod(glow, inAt, 0.0).rgb);
	}
	outColor = vec4(color, 1.0);
}
