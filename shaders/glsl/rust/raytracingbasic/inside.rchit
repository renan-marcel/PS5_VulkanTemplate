#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

layout (location = 0) rayPayloadInEXT vec4 found;
hitAttributeEXT vec2 inside;

void main()
{
	found = vec4(1.0 - inside.x - inside.y, inside, 1.0);
}
