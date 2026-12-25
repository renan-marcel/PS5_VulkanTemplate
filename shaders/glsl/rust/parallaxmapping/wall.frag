#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (binding = 1) uniform sampler2D colors;
// The normal, and the height in the last channel.
layout (binding = 2) uniform sampler2D heights;

layout (location = 0) in vec2 inPlace;
layout (location = 1) in vec3 inToLight;
layout (location = 2) in vec3 inToEye;

layout (location = 0) out vec4 outColor;

const uint PLAIN = 0;
const uint NORMAL = 1;
const uint OFFSET = 2;
const uint OCCLUSION = 3;
const uint METHODS = 4;
// A flat view would move the pictures too far.
const float FLATTEST = 0.2;
const float FEWEST = 12.0;
const float MOST = 48.0;
const float SHADOW_STEPS = 20.0;

vec2 across, down;

// Meters below the top of the stones.
float depth(vec2 place)
{
	return (1.0 - textureGrad(heights, place / scene.wall.z, across, down).a) * scene.relief;
}

// Where the eye's ray meets the stones, and how deep that is.
vec3 meet(vec2 place, vec3 eye)
{
	vec2 slope = -eye.xy / max(eye.z, FLATTEST);
	float steps = ceil(mix(MOST, FEWEST, eye.z));
	float layer = scene.relief / steps;
	float ray = 0.0, ground = depth(place);
	float before = 0.0, above = ground;
	for (float i = 0.0; i < steps && ray < ground; i++) {
		before = ray;
		above = ground;
		ray += layer;
		ground = depth(place + slope * ray);
	}
	// Both lines are straight between the last two steps.
	float gap = above - before, inside = ray - ground;
	float at = gap + inside > 0.0 ? mix(before, ray, gap / (gap + inside)) : 0.0;
	return vec3(place + slope * at, at);
}

// How much light passes the stones between this point and the top.
float lit(vec3 start, vec3 light)
{
	if (light.z <= 0.0) {
		return 0.0;
	}
	vec2 slope = light.xy / max(light.z, FLATTEST);
	float blocked = 0.0;
	for (float i = 1.0; i < SHADOW_STEPS; i++) {
		float part = i / SHADOW_STEPS;
		float ray = start.z * (1.0 - part);
		float over = ray - depth(start.xy + slope * (start.z - ray));
		// Nearby stones make a sharper edge.
		blocked = max(blocked, over * (1.0 - part));
	}
	return 1.0 - clamp(blocked * 12.0 / max(scene.relief, 1e-6), 0.0, 1.0);
}

void main()
{
	vec3 eye = normalize(inToEye);
	uint method = scene.method;
	bool shadow = scene.shadow != 0;
	if (scene.split != 0) {
		// Every method, and the last one again with shadows.
		float part = gl_FragCoord.x / scene.width * float(METHODS + 1);
		method = min(uint(part), METHODS - 1);
		shadow = part >= float(METHODS);
		float line = float(METHODS + 1) * 2.0 / scene.width;
		if (fract(part) < line && part > 1.0) {
			outColor = vec4(1.0);
			return;
		}
	}
	across = dFdx(inPlace) / scene.wall.z;
	down = dFdy(inPlace) / scene.wall.z;
	vec3 found = vec3(inPlace, 0.0);
	if (method == OFFSET) {
		found.xy -= eye.xy / max(eye.z, FLATTEST) * depth(inPlace);
	} else if (method == OCCLUSION) {
		found = meet(inPlace, eye);
	}
	// The wall ends where its stones end.
	if (any(greaterThan(abs(found.xy), scene.wall.xy))) {
		discard;
	}
	vec2 at = found.xy / scene.wall.z;
	vec3 color = textureGrad(colors, at, across, down).rgb;
	if (method == PLAIN) {
		outColor = vec4(color, 1.0);
		return;
	}
	vec3 normal = normalize(textureGrad(heights, at, across, down).xyz * 2.0 - 1.0);
	float distant = length(inToLight);
	vec3 light = inToLight / distant;
	float strength = 1.7 / (1.0 + distant * distant * 0.35);
	if (shadow && method == OCCLUSION) {
		strength *= lit(found, light);
	}
	float diffuse = max(dot(normal, light), 0.0);
	float shine = pow(max(dot(normal, normalize(light + eye)), 0.0), 48.0) * 0.25;
	outColor = vec4(color * (0.12 + diffuse * strength) + shine * strength * step(0.0, light.z), 1.0);
}
