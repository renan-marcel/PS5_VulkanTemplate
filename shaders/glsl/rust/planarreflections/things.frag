#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool MIRRORED = false;
// Draw the world under the floor without its picture, for a check.
layout (constant_id = 1) const bool THROUGH = false;

layout (set = 1, binding = 0) uniform sampler2D picture;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 color = inColor * texture(picture, inPlace).rgb;
	// The floor hides what is under it, so that is not in the mirror. Without a
	// floor nothing else hides it.
	if ((MIRRORED || THROUGH) && inPosition.y < 0.0) {
		discard;
	}
	if (MIRRORED && THROUGH) {
		vec3 image = inPosition * vec3(1.0, -1.0, 1.0);
		vec2 crossing = mix(scene.eye.xyz, image, scene.eye.y / (scene.eye.y - image.y)).xz;
		if (any(greaterThan(abs(crossing), vec2(scene.side)))) {
			discard;
		}
	}
	vec3 normal = normalize(inNormal);
	// The mirror sees each point from under the floor.
	vec3 eye = MIRRORED ? scene.eye.xyz * vec3(1.0, -1.0, 1.0) : scene.eye.xyz;
	vec3 to_eye = normalize(eye - inPosition);
	vec3 light = normalize(scene.light.xyz);
	float diffuse = max(dot(normal, light), 0.0);
	float shine = pow(max(dot(normal, normalize(light + to_eye)), 0.0), 40.0);
	vec3 around = mix(vec3(0.16, 0.13, 0.11), vec3(0.30, 0.36, 0.46), normal.y * 0.5 + 0.5);
	outColor = vec4(color * (around + diffuse * vec3(1.05, 0.98, 0.86)) + shine * 0.2, 1.0);
}
