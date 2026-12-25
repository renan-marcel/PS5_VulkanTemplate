#include "../rays/world.glsl"
#include "../rays/sky.glsl"
#include "found.glsl"

layout (location = 0) rayPayloadInEXT Found found;

// Fill in what every surface has. The normal is in the space of the object.
void meet(Thing thing, vec3 own_normal)
{
	// Scales that differ by axis bend normals the other way.
	vec3 normal = normalize((own_normal * gl_WorldToObjectEXT).xyz);
	found.normal = faceforward(normal, gl_WorldRayDirectionEXT, normal);
	found.far = gl_HitTEXT;
	found.id = thing.id;
	found.light = found.sunlight = found.mirror = vec3(0.0);
}

// Matte surfaces scatter light, metal mirrors it.
void surface(Thing thing, vec3 color, vec3 own_normal)
{
	meet(thing, own_normal);
	float metal = materials[thing.material].numbers.x;
	found.light = color * around(found.normal) * (1.0 - metal);
	found.sunlight = color * sun(found.normal) * (1.0 - metal);
	float edge = pow(1.0 - max(dot(-gl_WorldRayDirectionEXT, found.normal), 0.0), 5.0);
	found.mirror = mix(color, vec3(1.0), edge) * metal;
}
