#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

layout (location = 0) rayPayloadInEXT vec4 found;

void main()
{
	found = vec4(0.0, 0.0, 0.2, 0.0);
}
