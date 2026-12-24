#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

struct Object {
	vec4 ball;
	vec4 turn; // Axis, and radians per second.
};
layout (set = 0, binding = 1) readonly buffer Objects { Object objects[]; };

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in uint inId;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outPlace;
layout (location = 3) out vec3 outFacing;
layout (location = 4) flat out uint outId;

// Turn around an axis.
vec3 turned(vec3 v, vec3 axis, float angle)
{
	return v * cos(angle) + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - cos(angle));
}

void main()
{
	Object object = objects[inId];
	// Each rock has a shape of its own, inside its ball.
	uvec3 parts = uvec3(inId * 2654435761u) >> uvec3(8, 14, 20) & 63u;
	vec3 size = 1.0 - 0.35 * vec3(parts) / 63.0;
	float angle = object.turn.w * scene.time + float(inId & 1023u) * 0.00614;
	vec3 position = object.ball.xyz + turned(inPosition * size, object.turn.xyz, angle) * object.ball.w;
	outPosition = position;
	outNormal = turned(inNormal / size, object.turn.xyz, angle);
	outPlace = inPosition;
	outFacing = inNormal;
	outId = inId;
	gl_Position = scene.projection * scene.view * vec4(position, 1.0);
}
