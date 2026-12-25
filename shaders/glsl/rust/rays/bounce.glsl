// Light from a square lamp that looks down, and light that surfaces scatter.
// Needs room.glsl, a scene, and chance.glsl. All results are for a white surface:
// its color comes later.
//
// The numbers of the room: strength of the lamp, and of what comes from outside.
// Its second flag swaps red and green everywhere.

#define HIT_ONLY
#include "../raytracingreflections/hit.glsl"
layout (location = 0) rayPayloadEXT Hit found;

const float PI = 3.14159265;

layout (location = 1) rayPayloadEXT float open;

vec3 lamp_color()
{
	return vec3(1.0, 0.86, 0.66) * room.numbers.x;
}

vec3 outside(vec3 way)
{
	return mix(vec3(0.5, 0.6, 0.8), vec3(0.9, 0.95, 1.0), way.y * 0.5 + 0.5) * room.numbers.y;
}

vec3 painted(vec3 color)
{
	return room.flags.y != 0 ? color.grb : color;
}

// Light from one point of the lamp, as if all of it was like that point.
vec3 from_lamp(vec3 place, vec3 normal, vec2 at)
{
	float half_ = room.light.w;
	vec2 moved = (at * 2.0 - 1.0) * half_;
	vec3 to = room.light.xyz + vec3(moved.x, 0.0, moved.y) - place;
	float far = length(to);
	vec3 way = to / far;
	float seen = max(dot(way, normal), 0.0) * max(way.y, 0.0);
	if (seen <= 0.0 || room.numbers.x <= 0.0) {
		return vec3(0.0);
	}
	open = 0.0;
	uint flags = gl_RayFlagsOpaqueEXT | gl_RayFlagsTerminateOnFirstHitEXT | gl_RayFlagsSkipClosestHitShaderEXT;
	// The lamp is in the scene as well.
	traceRayEXT(scene, flags, 0xff, 0, 0, 1, place, 0.0, way, far - 0.002, 1);
	return lamp_color() * open * seen * 4.0 * half_ * half_ / (far * far * PI);
}

// More ways where they count more, so each one has the same weight.
vec3 scattered(vec3 normal, vec2 at)
{
	vec3 side = normalize(cross(normal, abs(normal.y) < 0.9 ? vec3(0, 1, 0) : vec3(1, 0, 0)));
	float angle = at.y * 2.0 * PI;
	vec2 flat_ = sqrt(at.x) * vec2(cos(angle), sin(angle));
	return side * flat_.x + cross(side, normal) * flat_.y + normal * sqrt(1.0 - at.x);
}
