#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in uint inId;

layout (location = 0) out vec3 outPlace;
layout (location = 1) out vec3 outNormal;
layout (location = 2) flat out vec3 outColor;

void main()
{
	Object object = trees[inId];
	float turn = random(vec2(inId, 5)) * 6.2831853;
	mat2 around = mat2(cos(turn), sin(turn), -sin(turn), cos(turn));
	vec3 position = inPosition;
	position.xz = around * position.xz;
	outNormal = inNormal;
	outNormal.xz = around * outNormal.xz;
	outPlace = object.ball.xyz + position * object.size.xyz;
	outColor = mix(vec3(0.16, 0.30, 0.10), vec3(0.38, 0.42, 0.13), random(vec2(inId, 9)));
	gl_Position = scene.projection * scene.view * vec4(outPlace, 1.0);
}
