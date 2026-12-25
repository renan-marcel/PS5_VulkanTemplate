#version 450
#extension GL_GOOGLE_include_directive : require
#include "solid.glsl"

layout (location = 0) flat in vec3 inMiddle;
layout (location = 1) flat in vec3 inSize;

layout (depth_any) out float gl_FragDepth;

// The box must cover all of the pixel, so its four corners must. The farthest
// place of the front is at one of them.
void main()
{
	float far = 0.0;
	for (int i = 0; i < 4; i++) {
		// A little outside of the pixel, for the last bits.
		vec2 corner = floor(gl_FragCoord.xy) + vec2(i & 1, i >> 1) * 1.04 - 0.02;
		vec2 at = corner * vec2(settings.eye.w, settings.front.w) - 1.0;
		vec3 way = settings.front.xyz + at.x * settings.right.xyz + at.y * settings.up.xyz;
		way = mix(way, vec3(1e-7), lessThan(abs(way), vec3(1e-7)));
		vec3 middle = (inMiddle - settings.eye.xyz) / way;
		vec3 size = abs(inSize / way);
		vec3 enters = middle - size, leaves = middle + size;
		float enter = max(enters.x, max(enters.y, enters.z));
		float leave = min(leaves.x, min(leaves.y, leaves.z));
		if (enter >= leave || enter <= settings.right.w) {
			discard;
		}
		far = max(far, enter);
	}
	// The way is one unit deep, so this is the distance along the camera's axis.
	gl_FragDepth = clamp(settings.up.w * (settings.right.w / far - 1.0), 0.0, 1.0);
}
