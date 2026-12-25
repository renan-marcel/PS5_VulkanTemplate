#version 460
#extension GL_EXT_ray_tracing : require

layout (location = 0) rayPayloadInEXT vec4 found;

void main()
{
	found = vec4(gl_HitTEXT, float(gl_PrimitiveID), float(gl_InstanceCustomIndexEXT), 2.0);
}
