#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

layout (location = 0) rayPayloadInEXT vec4 result;

void main()
{
	result = vec4(-1.0);
}
