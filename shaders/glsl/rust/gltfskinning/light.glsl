#include "scene.glsl"

layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;

// How much of nine places around gets the light.
float lit(vec3 position, vec3 normal)
{
	// Away from the surface, or it would shadow itself.
	vec3 from = position + normal * scene.texel * 2.0;
	vec3 at = (scene.map * vec4(from, 1.0)).xyz;
	if (any(greaterThan(abs(at), vec3(1.0)))) {
		// The map ends there, and nothing far away has a shadow.
		return 1.0;
	}
	at.xy = at.xy * 0.5 + 0.5;
	vec2 texel = 1.0 / vec2(textureSize(map, 0).xy);
	float sum = 0.0;
	for (int y = -1; y <= 1; y++) {
		for (int x = -1; x <= 1; x++) {
			sum += textureGrad(map, vec4(at.xy + vec2(x, y) * texel * 1.5, 0.0, at.z), vec2(0.0), vec2(0.0));
		}
	}
	return sum / 9.0;
}

vec3 shade(vec3 position, vec3 normal, vec3 color, float shine)
{
	vec3 light = normalize(scene.light.xyz);
	vec3 eye = normalize(scene.eye.xyz - position);
	float free = lit(position, normal);
	vec3 around = mix(vec3(0.20, 0.19, 0.18), vec3(0.42, 0.47, 0.55), normal.y * 0.5 + 0.5);
	float diffuse = max(dot(normal, light), 0.0) * free;
	float gloss = pow(max(dot(normal, normalize(light + eye)), 0.0), 60.0) * free * shine;
	return color * (around + diffuse * vec3(1.05, 1.0, 0.92)) + gloss;
}
