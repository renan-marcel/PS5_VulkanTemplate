#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

layout (location = 0) rayPayloadInEXT vec4 result;
hitAttributeEXT vec3 at;

void main()
{
	result = vec4(at, gl_HitTEXT);
}
