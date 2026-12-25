#version 450
#extension GL_GOOGLE_include_directive : require
#include "images.glsl"
#include "more.glsl"

layout (location = 0) out vec4 outColor;

// Reflections, air, and the limited range of a screen.
void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	float depth = texelFetch(depths, pixel, 0).r;
	vec3 color = texelFetch(lights, pixel, 0).rgb;
	float shine = texelFetch(colors, pixel, 0).a;
	float away = away_of(depth, scene.lens);
	if (depth < 1.0 && shine > 0.0 && (scene.effects & REFLECTIONS) != 0) {
		vec3 seen = place_of(inAt, depth, scene.lens);
		vec3 normal = unfold(texelFetch(normals, pixel, 0).zw);
		vec3 way = normalize(seen);
		float flat_on = max(dot(-way, normal), 0.0);
		vec4 found = air_at(mirrored, depths, inAt, away, scene.lens);
		vec3 place = scene.eye.xyz + to_world(seen);
		vec3 other = vec3(0.0);
		if ((scene.effects & RAY_MIRRORS) != 0) {
			// Rays always have an answer. Pixels without shine have none.
			found = vec4(found.rgb / max(found.a, 1e-3), 1.0);
		} else if (part_of(place + to_world(normal) * 0.05) == 2) {
			other = pow(textureLod(stars, to_world(reflect(way, normal)), 1.0).rgb, vec3(1.4)) * 0.55;
		}
		color += (found.rgb + other * (1.0 - found.a)) * shine * mix(0.30, 1.0, pow(1.0 - flat_on, 4.0));
	}
	if ((scene.effects & AIR) != 0) {
		vec4 dust = air_at(air, depths, inAt, away, scene.lens);
		color = color * dust.a + dust.rgb;
	}
	outColor = vec4(1.0 - exp(-color * 1.35), 1.0);
}
