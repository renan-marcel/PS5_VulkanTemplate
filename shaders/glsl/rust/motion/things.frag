#version 450
#extension GL_GOOGLE_include_directive : require
#include "surface.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) flat in float inKind;
layout (location = 5) in vec4 inNow;
layout (location = 6) in vec4 inBefore;

void main()
{
	vec3 color = inColor, normal = normalize(inNormal);
	if (inKind >= 0.0) {
		vec4 leaf = texture(leaves, vec3(inPlace, inKind), scene.detail);
		if (leaf.a < 0.5) {
			discard;
		}
		color = leaf.rgb * 1.2;
		// Light also goes through leaves.
		normal = vec3(0.0, 1.0, 0.0);
	} else if (inKind == -2.0) {
		// Tiles, which become a tone where they are smaller than a pixel.
		vec2 at = inPosition.xz, wide = fwidth(at) * exp2(scene.detail);
		vec2 wave = abs(fract(at * 0.5) * 2.0 - 1.0) - 0.5;
		wave = clamp(wave / max(wide, 1e-4) + 0.5, 0.0, 1.0);
		float tile = mix(wave.x, 1.0 - wave.x, wave.y);
		tile = mix(tile, 0.5, smoothstep(0.4, 1.0, max(wide.x, wide.y)));
		color *= mix(0.80, 1.05, tile);
	} else if (inKind == -3.0) {
		// Black and white, for the most contrast.
		color = mod(floor(inPlace.x * 6.0), 2.0) == 0.0 ? vec3(0.03) : vec3(1.0);
	}
	outColor = vec4(shade(inPosition, normal, color, 0.1), 1.0);
	moved(inNow, inBefore);
}
