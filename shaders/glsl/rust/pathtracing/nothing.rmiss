#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

#include "found.glsl"

layout (location = 0) rayPayloadInEXT Found found;

void main()
{
	found.far = -1.0;
}
