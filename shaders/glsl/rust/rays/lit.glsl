// How surfaces look, the same in the picture and in what mirrors show. Needs
// LIT, the set of these two, HEAVEN and MAP, and room.glsl.
layout (set = LIT, binding = HEAVEN) uniform samplerCube heaven;
#include "open.glsl"

vec3 heaven_at(vec3 way, float rough)
{
	return min(textureLod(heaven, vec3(way.x, -way.y, way.z), rough * 40.0).rgb * 1.5, 6.0);
}

vec3 lit(vec3 place, vec3 normal, vec3 color)
{
	return color * (around(normal) * DUSK + lamp(place, normal) * open_at(place, normal));
}

// Only the shiniest surfaces are smooth.
float rough_of(float shine)
{
	return shine > 0.9 ? 0.0 : (1.0 - shine) * 0.1;
}

// The light of a surface and what it mirrors. `shine` goes from 0 to 1.
vec3 with_mirrored(vec3 light, vec3 mirrored, vec3 color, float shine, vec3 way, vec3 normal)
{
	float grazing = pow(clamp(1.0 + dot(way, normal), 0.0, 1.0), 5.0);
	float strength = shine * mix(0.6, 1.0, grazing);
	// Metals color what they mirror.
	return light * (1.0 - strength) + mirrored * mix(color, vec3(1.0), 0.3 + 0.7 * grazing) * strength;
}
