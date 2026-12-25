#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 way = normalize(inWay);
	float up = max(way.y, 0.0);
	vec3 color = mix(vec3(0.62, 0.70, 0.80), vec3(0.17, 0.34, 0.62), pow(up, 0.6));
	float sun = max(dot(way, scene.light.xyz), 0.0);
	color = mix(color, vec3(0.95, 0.82, 0.62), pow(sun, 6.0) * 0.6);
	color += vec3(1.0, 0.9, 0.7) * smoothstep(0.9994, 0.99965, sun);
	vec2 at = way.xz / (up + 0.15) * 1.8 + 60.0;
	float cloud = noise(at) * 0.55 + noise(at * 2.2 + 7.0) * 0.28 + noise(at * 4.9 + 3.0) * 0.17;
	cloud = smoothstep(0.52, 0.85, cloud) * smoothstep(0.05, 0.3, up);
	outColor = vec4(mix(color, vec3(0.97, 0.95, 0.92), cloud * 0.6), 1.0);
}
