#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;

// The same numbers on every GPU.
uint mixed(uvec3 v)
{
	uint h = v.x * 1597334677u ^ v.y * 3812015801u ^ v.z * 2798796415u;
	h = (h ^ (h >> 15)) * 2654435761u;
	return h ^ (h >> 13);
}

void main()
{
	vec3 way = normalize(inWay);
	// Stars on the sides of a cube, at most one in each cell.
	vec3 size = abs(way);
	float most = max(size.x, max(size.y, size.z));
	int side = size.x == most ? 0 : size.y == most ? 1 : 2;
	vec3 face = way / most;
	vec2 at = (side == 0 ? face.yz : side == 1 ? face.zx : face.xy) * 90.0 + 100.0;
	uint hash = mixed(uvec3(uvec2(at), side * 2 + (face[side] > 0.0 ? 1 : 0)));
	vec3 color = vec3(0.012, 0.013, 0.022);
	if ((hash & 7u) == 0u) {
		vec2 middle = 0.3 + 0.4 * vec2(hash >> 8 & 255u, hash >> 16 & 255u) / 255.0;
		float light = float(hash >> 24) / 255.0;
		float away = distance(fract(at), middle);
		color += (0.25 + 0.75 * light * light) * (1.0 - smoothstep(0.03, 0.09, away)) * mix(vec3(1.0, 0.85, 0.7), vec3(0.75, 0.85, 1.0), light);
	}
	// A planet far away.
	vec3 middle = normalize(vec3(0.14, 0.20, -0.97));
	float near = dot(way, middle);
	float edge = sqrt(max(1.0 - near * near, 0.0)) / 0.21;
	if (near > 0.0) {
		vec3 out_ = (way - middle * near) / 0.21;
		vec3 normal = normalize(out_ - middle * sqrt(max(1.0 - edge * edge, 0.0)));
		float band = sin(normal.y * 19.0 + sin(normal.y * 7.0) * 2.0) * 0.5 + 0.5;
		vec3 ground = mix(vec3(0.62, 0.38, 0.24), vec3(0.88, 0.72, 0.52), band);
		float lit = max(dot(normal, scene.light.xyz), 0.0);
		vec3 planet = ground * (0.015 + lit * 1.1);
		color = mix(planet, color, smoothstep(0.992, 1.0, edge));
		// Its air.
		color += vec3(0.95, 0.60, 0.35) * 0.25 * exp(-max(edge - 1.0, 0.0) * 14.0) * step(1.0, edge) * max(dot(normalize(out_), scene.light.xyz) + 0.3, 0.0);
	}
	outColor = vec4(color, 1.0);
}
