#include "scene.glsl"

// WHAT is 0 for things, 1 for the robot, and 2 for rocks.


layout (constant_id = 0) const bool CAST = false;

layout (push_constant) uniform Push {
	uint map;
} push;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) in vec3 inKind; // And what it moves with, and a number of its own.
#if WHAT == 1
layout (location = 5) in uvec4 inJoints;
layout (location = 6) in vec4 inWeights;
#elif WHAT == 2
layout (location = 5) in uint inId;
#endif

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec2 outPlace;
layout (location = 3) out vec3 outColor;
layout (location = 4) flat out vec2 outKind;
layout (location = 5) out vec4 outNow;
layout (location = 6) out vec4 outBefore;

#if WHAT == 1
mat4 mixed(bool before)
{
	mat4 sum = mat4(0.0);
	for (int i = 0; i < 4; i++) {
		sum += (before ? scene.joints_before[inJoints[i]] : scene.joints[inJoints[i]]) * inWeights[i];
	}
	return sum;
}
#endif

vec3 turned(vec3 v, vec3 axis, float angle)
{
	return v * cos(angle) + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - cos(angle));
}

void main()
{
	vec3 now = inPosition, before = inPosition, normal = inNormal, color = inColor;
	vec2 kind = inKind.xz;
#if WHAT == 0
	{
		int mover = int(inKind.y);
		if (mover > 0) {
			now = (scene.places[mover - 1] * vec4(inPosition, 1.0)).xyz;
			before = (scene.places_before[mover - 1] * vec4(inPosition, 1.0)).xyz;
			normal = mat3(scene.places[mover - 1]) * inNormal;
		}
	}
#elif WHAT == 1
	{
		mat4 place = mixed(false);
		now = (place * vec4(inPosition, 1.0)).xyz;
		before = (mixed(true) * vec4(inPosition, 1.0)).xyz;
		normal = mat3(place) * inNormal;
		kind = vec2(ROBOT, 0.0);
	}
#else
	{
		uint id = inId;
		vec4 ball = rocks[id].ball;
		// Each rock has a shape and a turn of its own, inside its ball.
		uvec3 parts = uvec3(id * 2654435761u) >> uvec3(8, 14, 20) & 63u;
		vec3 size = 1.0 - 0.35 * vec3(parts) / 63.0;
		vec3 axis = normalize(vec3(parts.zxy) / 31.5 - vec3(1.0, 0.98, 0.96));
		float speed = 0.03 + 0.3 * float(parts.y) / 63.0;
		now = ball.xyz + turned(inPosition * size, axis, speed * scene.time + float(id)) * ball.w;
		before = ball.xyz + turned(inPosition * size, axis, speed * scene.time_before + float(id)) * ball.w;
		normal = turned(inNormal / size, axis, speed * scene.time + float(id));
		color = mix(vec3(0.33, 0.29, 0.26), vec3(0.50, 0.46, 0.42), float(parts.z) / 63.0);
		kind = vec2(STONE, 0.0);
	}
#endif
	outPosition = now;
	outNormal = normal;
	outPlace = inPlace;
	outColor = color;
	outKind = kind;
	outNow = scene.all * vec4(now, 1.0);
	outBefore = scene.all_before * vec4(before, 1.0);
	gl_Position = CAST ? scene.maps[push.map] * vec4(now, 1.0) : scene.projection * scene.view * vec4(now, 1.0);
}
