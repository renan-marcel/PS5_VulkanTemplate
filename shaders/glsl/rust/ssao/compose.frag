#version 450
#extension GL_GOOGLE_include_directive : require
#include "lens.glsl"

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	vec4 lens;
	vec4 light; // As the camera sees it.
	vec4 up;
	vec4 background;
	float radius;
	uint on;
	uint alone; // Only how open each point is.
} scene;
layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D depths;
layout (set = 1, binding = 3) uniform sampler2D open;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

// The small image at this pixel, only from points of the same surface.
float open_at(vec3 place, vec3 normal, ivec2 size)
{
	ivec2 small = textureSize(open, 0);
	vec2 at = inAt * vec2(small) - 0.5;
	ivec2 corner = ivec2(floor(at));
	vec2 part = at - vec2(corner);
	float sum = 0.0, weights = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 step = ivec2(i & 1, i >> 1);
		ivec2 other = clamp(corner + step, ivec2(0), small - 1);
		ivec2 there = stands_for(other, small, size);
		vec3 seen = place_of((vec2(there) + 0.5) / vec2(size), texelFetch(depths, there, 0).r, scene.lens);
		vec2 close = mix(1.0 - part, part, vec2(step));
		float same = max(1.0 - abs(dot(seen - place, normal)) / (0.15 * scene.radius), 0.0);
		float weight = close.x * close.y * same + 1e-5;
		sum += texelFetch(open, other, 0).r * weight;
		weights += weight;
	}
	return sum / weights;
}

void main()
{
	ivec2 pixel = ivec2(gl_FragCoord.xy);
	ivec2 size = textureSize(depths, 0);
	float depth = texelFetch(depths, pixel, 0).r;
	if (depth >= 1.0) {
		outColor = scene.alone != 0 ? vec4(1.0) : scene.background;
		return;
	}
	vec3 place = place_of((vec2(pixel) + 0.5) / vec2(size), depth, scene.lens);
	vec4 folded = texelFetch(normals, pixel, 0);
	float free = scene.on != 0 ? open_at(place, unfold(folded.xy), size) : 1.0;
	if (scene.alone != 0) {
		outColor = vec4(vec3(free), 1.0);
		return;
	}
	vec3 normal = unfold(folded.zw);
	vec3 color = texelFetch(colors, pixel, 0).rgb;
	float diffuse = max(dot(normal, scene.light.xyz), 0.0);
	float shine = pow(max(dot(normal, normalize(scene.light.xyz - normalize(place))), 0.0), 32.0);
	vec3 around = mix(vec3(0.40, 0.37, 0.34), vec3(0.62, 0.68, 0.76), dot(normal, scene.up.xyz) * 0.5 + 0.5);
	// Only the light from everywhere is hidden by corners.
	outColor = vec4(color * (around * free + diffuse * vec3(0.55, 0.50, 0.42)) + shine * 0.12, 1.0);
}
