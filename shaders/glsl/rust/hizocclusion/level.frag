#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 0, binding = 3) uniform sampler2D depths;

layout (push_constant) uniform Settings {
	int level;
	float near;
} settings;

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;

// One level of the farthest depths. Bright is far, and blue hides nothing.
void main()
{
	ivec2 size = textureSize(depths, settings.level), first = textureSize(depths, 0);
	vec4 at = scene.projection * scene.view * vec4(scene.eye.xyz + inWay, 1.0);
	ivec2 pixel = ivec2((at.xy / at.w * 0.5 + 0.5) * vec2(first));
	float depth = texelFetch(depths, min(pixel >> settings.level, size - 1), settings.level).r;
	float away = settings.near / max(1.0 - depth, 1e-6);
	outColor = depth >= 1.0 ? vec4(0.10, 0.14, 0.34, 1.0) : vec4(vec3(log2(1.0 + away) / 10.0), 1.0);
}
