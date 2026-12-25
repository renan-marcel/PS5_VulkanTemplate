#version 450
#extension GL_GOOGLE_include_directive : require
#include "images.glsl"

layout (location = 1) in vec3 inColor;
layout (location = 2) in float inAway;

layout (location = 0) out vec4 outColor;

void main()
{
	// The depth belongs to a pass that is over, so test it here.
	ivec2 pixel = ivec2(gl_FragCoord.xy * exp2(scene.detail));
	if (inAway > away_of(texelFetch(depths, pixel, 0).r, scene.lens)) {
		discard;
	}
	float ends = 1.0 - inAt.y * inAt.y;
	float shape = exp(-inAt.x * inAt.x * 5.0) * ends;
	outColor = vec4(1.0 - exp(-inColor * 5.0 * shape), 0.0) * step(abs(inAt.x), 1.0);
}
