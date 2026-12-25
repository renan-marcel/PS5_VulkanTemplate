#version 460
#extension GL_GOOGLE_include_directive : require
#include "../rays/room.glsl"
#define LIT 2
#define HEAVEN 0
#define MAP 1
#include "../rays/lit.glsl"

layout (constant_id = 0) const uint SHINE = 0; // In percent.

layout (location = 0) in vec3 inPlace;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inColor;
layout (location = 0) out vec4 outColor;

void main()
{
	if (inPlace.y < 0.001) {
		discard;
	}
	vec3 normal = normalize(inNormal);
	// The ray from the floor that brings it to the camera.
	vec3 eye = room.back[3].xyz * vec3(1.0, -1.0, 1.0), way = normalize(inPlace - eye);
	normal = faceforward(normal, way, normal);
	float shine = float(SHINE) / 100.0;
	vec3 light = lit(inPlace, normal, inColor);
	if (shine > 0.0) {
		light = with_mirrored(light, heaven_at(reflect(way, normal), rough_of(shine)), inColor, shine, way, normal);
	}
	outColor = vec4(expose(light), 1.0);
}
