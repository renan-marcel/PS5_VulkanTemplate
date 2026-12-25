#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "hit_common.glsl"

hitAttributeEXT vec2 inside;

void main()
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	Corner at = corner(thing, gl_PrimitiveID, inside);
	surface(thing, materials[thing.material].color * at.color, at.normal);
}
