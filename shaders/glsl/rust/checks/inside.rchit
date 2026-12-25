#version 460
#extension GL_EXT_ray_tracing : require

layout (location = 0) rayPayloadInEXT vec4 found;
hitAttributeEXT vec2 inside;

void main()
{
	found = vec4(inside, float(gl_InstanceCustomIndexEXT), 1.0);
}
