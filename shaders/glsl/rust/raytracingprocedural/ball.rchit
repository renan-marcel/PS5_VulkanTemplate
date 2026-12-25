#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "../raytracingmaterials/hit_common.glsl"

hitAttributeEXT vec3 at;

void main()
{
	Thing thing = things[gl_InstanceCustomIndexEXT];
	surface(thing, materials[thing.material].color, at);
}
