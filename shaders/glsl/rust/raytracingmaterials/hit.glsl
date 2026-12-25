#include "hit_common.glsl"

hitAttributeEXT vec2 inside;

// Fill in what every triangle has.
Material common_parts(out Corner corner_)
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	corner_ = corner(thing, gl_PrimitiveID, inside);
	meet(thing, corner_.normal);
	return materials[thing.material];
}
