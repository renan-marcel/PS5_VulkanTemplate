#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../common/noise.glsl"

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;

void main()
{
	vec3 way = normalize(inWay);
	// Under the horizon only for a check, which sees the sky in the water.
	way.y = abs(way.y);
	vec3 color = mix(vec3(0.78, 0.78, 0.78), vec3(0.20, 0.38, 0.66), pow(way.y, 0.55));
	float sun = max(dot(way, scene.light.xyz), 0.0);
	color += vec3(1.0, 0.75, 0.45) * (0.30 * pow(sun, 8.0) + 0.5 * pow(sun, 200.0));
	color += vec3(1.0, 0.9, 0.7) * smoothstep(0.99935, 0.9996, sun);
	vec2 at = way.xz / (way.y + 0.12) * 1.6 + 40.0;
	float cloud = noise(at) * 0.55 + noise(at * 2.3 + 7.0) * 0.28 + noise(at * 5.1 + 3.0) * 0.17;
	cloud = smoothstep(0.50, 0.80, cloud) * smoothstep(0.02, 0.25, way.y);
	outColor = vec4(mix(color, vec3(0.96, 0.94, 0.92), cloud * 0.75), 1.0);
}
