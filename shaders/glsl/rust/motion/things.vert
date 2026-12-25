#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const bool CAST = false; // For the shadow map.

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) in vec3 inKind;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec2 outPlace;
layout (location = 3) out vec3 outColor;
// The picture of a plant, -1 for plain things, -2 for the ground, and those that
// move from -3 down.
layout (location = 4) flat out float outKind;
layout (location = 5) out vec4 outNow;
layout (location = 6) out vec4 outBefore;

// Plants bend in the wind. The second number of a plant's kind is the height of
// its foot over the ground, so its tips move most.
vec3 bent(float time)
{
	float high = max(inPosition.y, 0.0);
	float wave = sin(time * 2.1 + inPosition.x * 0.7) + 0.5 * sin(time * 3.7 + inPosition.z);
	return inPosition + vec3(1.0, 0.0, 0.4) * wave * high * high * 0.05;
}

void main()
{
	vec3 now = inPosition, before = inPosition;
	outNormal = inNormal;
	if (inKind.x >= 0.0) {
		now = bent(scene.time);
		before = bent(scene.time_before);
	} else if (inKind.x < -2.5) {
		int mover = int(-2.5 - inKind.x);
		now = (scene.places[mover] * vec4(inPosition, 1.0)).xyz;
		before = (scene.places_before[mover] * vec4(inPosition, 1.0)).xyz;
		outNormal = mat3(scene.places[mover]) * inNormal;
	}
	outPosition = now;
	outPlace = inPlace;
	outColor = inColor;
	outKind = inKind.x;
	outNow = scene.all * vec4(now, 1.0);
	outBefore = scene.all_before * vec4(before, 1.0);
	gl_Position = CAST ? scene.map * vec4(now, 1.0) : scene.projection * scene.view * vec4(now, 1.0);
}
