#version 460
#extension GL_EXT_ray_tracing : require

layout (constant_id = 0) const float RED = 0.0;

layout (location = 0) rayPayloadInEXT vec4 found;

void main()
{
	found = vec4(RED, -1.0, -1.0, 3.0);
}
