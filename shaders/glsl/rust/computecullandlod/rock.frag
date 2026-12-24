#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 0, binding = 2) uniform sampler2DArray rocks;

layout (push_constant) uniform Settings {
	uint lod;
	uint paint;    // Color each level of detail.
	uint pictures;
} settings;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inPlace;
layout (location = 3) in vec3 inFacing;
layout (location = 4) flat in uint inId;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 normal = normalize(inNormal);
	// The picture from three sides.
	vec3 part = pow(abs(normalize(inFacing)), vec3(4.0));
	part /= part.x + part.y + part.z;
	float layer = float(inId % settings.pictures);
	vec3 color = texture(rocks, vec3(inPlace.yz * 0.7, layer)).rgb * part.x
		+ texture(rocks, vec3(inPlace.zx * 0.7, layer)).rgb * part.y
		+ texture(rocks, vec3(inPlace.xy * 0.7, layer)).rgb * part.z;
	color *= mix(vec3(0.75, 0.72, 0.70), vec3(1.15, 1.02, 0.88), float(inId * 2654435761u >> 24) / 255.0);
	if (settings.paint != 0) {
		const vec3 paints[5] = vec3[](vec3(1.0, 0.25, 0.2), vec3(1.0, 0.75, 0.15),
			vec3(0.3, 0.95, 0.3), vec3(0.25, 0.6, 1.0), vec3(0.8, 0.45, 1.0));
		color = mix(color, paints[settings.lod], 0.75);
	}
	float diffuse = max(dot(normal, scene.light.xyz), 0.0);
	color *= vec3(0.055, 0.06, 0.085) + diffuse * vec3(1.55, 1.4, 1.2);
	// Dust between the rocks.
	float away = distance(inPosition, scene.eye.xyz);
	color = mix(color, vec3(0.075, 0.065, 0.075), 1.0 - exp(-away * away / 90000.0));
	outColor = vec4(color, 1.0);
}
