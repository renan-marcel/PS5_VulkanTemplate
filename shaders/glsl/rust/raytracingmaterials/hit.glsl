#include "../rays/world.glsl"
#include "found.glsl"

layout (location = 0) rayPayloadInEXT Found found;
hitAttributeEXT vec2 inside;

// Fill in what every material has.
Material common_parts(out Corner corner_)
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	corner_ = corner(thing, gl_PrimitiveID, inside);
	// Scales that differ by axis bend normals the other way.
	vec3 normal = normalize((corner_.normal * gl_WorldToObjectEXT).xyz);
	found.normal = faceforward(normal, gl_WorldRayDirectionEXT, normal);
	found.far = gl_HitTEXT;
	found.id = thing.id;
	found.light = found.sunlight = found.mirror = vec3(0.0);
	return materials[thing.material];
}
