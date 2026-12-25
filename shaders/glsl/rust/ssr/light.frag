#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D depths;
layout (set = 1, binding = 3) uniform samplerCube around;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	vec3 place = place_of(inAt, texelFetch(depths, pixel, 0).r, scene.lens);
	if (texelFetch(depths, pixel, 0).r >= 1.0) {
		outColor = vec4(sky(around, to_world(normalize(place)), 0.0), 1.0);
		return;
	}
	vec3 normal = to_world(unfold(texelFetch(normals, pixel, 0).zw));
	outColor = vec4(lit(texelFetch(colors, pixel, 0).rgb, normal), 1.0);
}
