#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in uint inId;

layout (location = 0) out vec3 outPlace;
layout (location = 1) out vec3 outNormal;
layout (location = 2) out vec3 outInside; // In meters from the middle of the foot.
layout (location = 3) flat out vec4 outColor;
layout (location = 4) flat out float outKind;

void main()
{
	Object object = boxes[inId];
	outInside = (inPosition + vec3(0.0, 1.0, 0.0)) * object.size.xyz;
	outPlace = object.ball.xyz + inPosition * object.size.xyz;
	outNormal = inNormal;
	outKind = object.size.w;
	float one = random(vec2(inId, 3)), two = random(vec2(inId, 7));
	vec3 color;
	if (outKind == 0.0) {
		color = mix(mix(vec3(0.62, 0.52, 0.44), vec3(0.70, 0.69, 0.66), one), vec3(0.36, 0.42, 0.50), step(0.7, two));
	} else if (outKind == 1.0) {
		color = 0.15 + 0.75 * vec3(one, two, random(vec2(inId, 11)));
	} else {
		color = outKind == 2.0 ? vec3(0.45) : vec3(0.32, 0.22, 0.15);
	}
	outColor = vec4(color, two);
	gl_Position = scene.projection * scene.view * vec4(outPlace, 1.0);
}
