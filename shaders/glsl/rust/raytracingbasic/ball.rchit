#version 460
#extension GL_EXT_ray_tracing : require
#extension GL_GOOGLE_include_directive : require

layout (location = 0) rayPayloadInEXT vec4 found;

void main()
{
	// The ball is around zero, so a place on it is also its direction.
	vec3 place = gl_ObjectRayOriginEXT + gl_ObjectRayDirectionEXT * gl_HitTEXT;
	// Balls only grow evenly, so this turns directions too.
	vec3 normal = normalize(mat3(gl_ObjectToWorldEXT) * place);
	vec3 color = 0.5 + 0.5 * cos(vec3(0.0, 2.1, 4.2) + float(gl_InstanceCustomIndexEXT) * 2.1);
	float light = 0.2 + 0.8 * max(dot(normal, normalize(vec3(0.4, -0.8, 0.45))), 0.0);
	found = vec4(color * light, 1.0);
}
