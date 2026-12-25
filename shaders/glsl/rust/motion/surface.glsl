#include "scene.glsl"
#include "../common/outdoor.glsl"

layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;
layout (set = 0, binding = 2) uniform sampler2DArray leaves;

layout (location = 0) out vec4 outColor;
// From here to where the same surface was, in parts of the picture.
layout (location = 1) out vec2 outMotion;
// How far from the camera it was.
layout (location = 2) out float outWas;

void moved(vec4 now, vec4 before)
{
	outMotion = (before.xy / before.w - now.xy / now.w) * 0.5;
	outWas = before.w;
}

vec3 haze(vec3 way)
{
	return mix(vec3(0.66, 0.74, 0.82), vec3(0.24, 0.42, 0.68), pow(clamp(way.y, 0.0, 1.0), 0.6));
}

vec3 shade(vec3 place, vec3 normal, vec3 color, float shine)
{
	vec3 way = scene.eye.xyz - place;
	float away = length(way);
	float free = sun_reaches(map, scene.map, scene.texel, place, normal);
	color = outdoor(color, normal, way / away, scene.light.xyz, free, shine);
	return mix(color, haze(vec3(0.0)), smoothstep(12.0, 60.0, away));
}
