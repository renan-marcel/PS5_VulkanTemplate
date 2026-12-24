#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (constant_id = 0) const bool MIRRORED = false;
layout (constant_id = 1) const bool DRY = false; // Without what is under water.

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;

layout (location = 0) out vec4 outColor;

void main()
{
	if ((MIRRORED || DRY) && inPosition.y < 0.0) {
		discard;
	}
	if (max(inColor.r, max(inColor.g, inColor.b)) > 1.0) {
		// A lamp.
		outColor = vec4(inColor * 0.8, 1.0);
		return;
	}
	vec3 normal = normalize(inNormal);
	vec3 eye = MIRRORED ? scene.eye.xyz * vec3(1.0, -1.0, 1.0) : scene.eye.xyz;
	vec3 to_eye = normalize(eye - inPosition);
	vec3 light = scene.light.xyz;
	float diffuse = max(dot(normal, light), 0.0);
	float shine = pow(max(dot(normal, normalize(light + to_eye)), 0.0), 50.0) * 0.15;
	vec3 around = mix(vec3(0.20, 0.17, 0.15), vec3(0.34, 0.40, 0.52), normal.y * 0.5 + 0.5);
	vec3 color = inColor * (0.82 + 0.36 * noise((inPosition.xz + inPosition.y) * 7.0));
	// Wet close to the water.
	color *= mix(0.55, 1.0, smoothstep(0.02, 0.22, inPosition.y));
	color = color * (around + diffuse * vec3(1.15, 1.0, 0.82)) + shine;
	float far = 1.0 - exp(-pow(distance(eye, inPosition) / 75.0, 2.0));
	outColor = vec4(mix(color, vec3(0.70, 0.74, 0.80), far), 1.0);
}
