#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inPlace;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec3 inInside;
layout (location = 3) flat in vec4 inColor;
layout (location = 4) flat in float inKind;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 color = inColor.rgb;
	float shine = 0.0;
	if (inKind == 0.0 && abs(inNormal.y) < 0.5) {
		// Windows, which fade where they are smaller than a pixel.
		vec2 at = vec2(abs(inNormal.x) > 0.5 ? inInside.z : inInside.x, inInside.y) / vec2(1.9, 3.2);
		vec2 wide = max(fwidth(at), 1e-4);
		vec2 part = abs(fract(at) - 0.5);
		vec2 size = mix(vec2(0.28, 0.26), vec2(0.46, 0.36), step(0.7, inColor.a));
		vec2 inside = clamp((size - part) / wide + 0.5, 0.0, 1.0);
		float glass = inside.x * inside.y * step(1.0, at.y);
		glass = mix(glass, size.x * size.y * 4.0, smoothstep(0.35, 0.8, max(wide.x, wide.y)));
		color = mix(color, vec3(0.05, 0.07, 0.10), glass);
		shine = glass * 0.45;
	} else if (inKind == 1.0) {
		shine = 0.15;
	}
	outColor = vec4(outside(color, normalize(inNormal), inPlace, shine), 1.0);
}
