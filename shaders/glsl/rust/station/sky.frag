#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;
layout (location = 1) out vec4 outNormals;
layout (location = 2) out vec4 outGlow;
layout (location = 3) out vec2 outMotion;
layout (location = 4) out float outWas;

void main()
{
	outColor = vec4(0.0);
	outNormals = vec4(0.0);
	vec3 way = normalize(inWay);
	vec3 color = pow(texture(stars, way, scene.detail).rgb, vec3(1.4)) * 0.55;
	float near = dot(way, scene.light.xyz);
	color += vec3(1.0, 0.93, 0.80) * (smoothstep(0.9993, 0.9997, near) * 4.0 + 0.25 * pow(max(near, 0.0), 400.0));
	outGlow = vec4(color * 0.25, 1.0);
	vec4 now = scene.all * vec4(inWay, 0.0), before = scene.all_before * vec4(inWay, 0.0);
	outMotion = (before.xy / before.w - now.xy / now.w) * 0.5;
	outWas = before.w > 0.0 ? 1e6 : -1.0;
}
