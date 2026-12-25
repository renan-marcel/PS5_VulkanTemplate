#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../ssao/lens.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) flat in vec2 inKind;
layout (location = 5) in vec4 inNow;
layout (location = 6) in vec4 inBefore;

layout (location = 0) out vec4 outColor;   // The last is how much it shines.
layout (location = 1) out vec4 outNormals; // Of the side, and with its bumps.
layout (location = 2) out vec4 outGlow;    // A fourth of its own light.
layout (location = 3) out vec2 outMotion;
layout (location = 4) out float outWas;

#define SPREAD(at) fwidth(at)
#define LOOK(picture, at) texture(picture, at, scene.detail)
#include "surface.glsl"

void main()
{
	vec3 normal = normalize(inNormal);
	Paint found = paint(int(inKind.x + 0.5), inColor, inPlace, inKind.y, inPosition, normal);
	outColor = vec4(found.color, found.shine);
	vec2 folded = fold(mat3(scene.view) * normal);
	outNormals = vec4(folded, folded);
	outGlow = vec4(found.glow * 0.25, 1.0);
	outMotion = (inBefore.xy / inBefore.w - inNow.xy / inNow.w) * 0.5;
	outWas = inBefore.w;
}
