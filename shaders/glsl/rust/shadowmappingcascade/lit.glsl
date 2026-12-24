#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (set = 0, binding = 1) uniform sampler2DArray leaves;
layout (set = 0, binding = 2) uniform sampler2D earth;
#ifdef SEPARATE
layout (set = 0, binding = 3) uniform sampler2DShadow maps[MOST];
#else
layout (set = 0, binding = 3) uniform sampler2DArrayShadow maps;
#endif

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
// The picture of a plant, -1 for plain things and -2 for the ground.
layout (location = 4) flat in float inKind;
layout (location = 5) in float inDepth;

layout (location = 0) out vec4 outColor;

float light_at(uint map, vec3 at)
{
#ifdef SEPARATE
	// Without a feature, the number of a texture must be constant.
	switch (map) {
	case 0u: return textureLod(maps[0], at, 0.0);
	case 1u: return textureLod(maps[1], at, 0.0);
	case 2u: return textureLod(maps[2], at, 0.0);
	default: return textureLod(maps[3], at, 0.0);
	}
#else
	return textureGrad(maps, vec4(at.xy, map, at.z), vec2(0.0), vec2(0.0));
#endif
}

vec2 map_size()
{
#ifdef SEPARATE
	return vec2(textureSize(maps[0], 0));
#else
	return vec2(textureSize(maps, 0).xy);
#endif
}

// How much of nine places around gets the light.
float lit(uint map, vec3 normal)
{
	// Away from the surface, or it would shadow itself.
	vec3 from = inPosition + normal * scene.texels[map] * 1.5;
	vec3 at = (scene.maps[map] * vec4(from, 1.0)).xyz;
	at.xy = at.xy * 0.5 + 0.5;
	vec2 texel = 1.0 / map_size();
	float sum = 0.0;
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			sum += light_at(map, vec3(at.xy + vec2(x, y) * texel, at.z));
		}
	}
	return sum / 9.0;
}

void main()
{
	vec3 color = inColor;
	bool plant = inKind >= 0.0;
	if (plant) {
		vec4 leaf = texture(leaves, vec3(inPlace, inKind));
		if (leaf.a < 0.5) {
			discard;
		}
		color = leaf.rgb;
	} else if (inKind < -1.5) {
		color *= texture(earth, inPlace * 0.2).rgb;
	}
	vec3 normal = normalize(inNormal);
	vec3 light = normalize(scene.light.xyz);
	uint map = 0;
	float free = 1.0;
	if (scene.count > 0) {
		while (map + 1 < scene.count && inDepth > scene.ends[map]) {
			map++;
		}
		free = lit(map, normal);
		// The last tenth of each map fades into the next, or into full light.
		float start = map == 0 ? scene.near : scene.ends[map - 1];
		float end = scene.ends[map];
		float part = clamp((inDepth - mix(start, end, 0.9)) / (0.1 * (end - start)), 0.0, 1.0);
		if (part > 0.0) {
			float next = map + 1 < scene.count ? lit(map + 1, normal) : 1.0;
			free = mix(free, next, part);
		}
	}
	// Light also goes through leaves.
	float diffuse = plant ? 0.75 : max(dot(normal, light), 0.0);
	vec3 around = mix(vec3(0.22, 0.20, 0.17), vec3(0.34, 0.40, 0.50), normal.y * 0.5 + 0.5);
	color *= around + diffuse * free * vec3(1.15, 1.05, 0.88);
	if (scene.paint != 0 && scene.count > 0) {
		const vec3 paints[MOST] = vec3[](vec3(1.0, 0.35, 0.35), vec3(0.35, 1.0, 0.35),
			vec3(0.35, 0.45, 1.0), vec3(1.0, 0.95, 0.35));
		color *= paints[map];
	}
	float mist = 1.0 - exp(-pow(inDepth / 95.0, 3.0));
	outColor = vec4(mix(color, scene.background.rgb, mist), 1.0);
}
