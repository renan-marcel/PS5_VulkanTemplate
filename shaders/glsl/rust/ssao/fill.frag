#version 450
#extension GL_GOOGLE_include_directive : require
#include "lens.glsl"

layout (constant_id = 0) const uint SHINE = 0; // In percent.

layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D bumps;

layout (location = 0) in vec3 inNormal;
layout (location = 1) in vec2 inPlace;
layout (location = 2) in vec3 inColor;
layout (location = 3) in vec3 inSeen;

layout (location = 0) out vec4 outColor;
// The side of the triangle, then the same with its small bumps. Both are as the
// camera sees them.
layout (location = 1) out vec4 outNormals;

void main()
{
	vec3 normal = normalize(inNormal);
	// Which way the texture runs over the surface. Models may mirror it.
	vec3 x = dFdx(inSeen), y = dFdy(inSeen);
	vec2 u = dFdx(inPlace), v = dFdy(inPlace);
	vec3 across = cross(y, normal), along = cross(normal, x);
	vec3 right = across * u.x + along * v.x;
	vec3 down = across * u.y + along * v.y;
	float size = max(max(dot(right, right), dot(down, down)), 1e-20);
	// The two crosses turn with the side that the camera sees.
	float turned = dot(cross(x, y), normal) < 0.0 ? -1.0 : 1.0;
	vec3 bump = texture(bumps, inPlace).xyz * 2.0 - 1.0;
	vec3 fine = mat3(right, -down, normal * sqrt(size)) * (bump * vec3(turned, turned, 1.0));
	outColor = vec4(inColor * texture(colors, inPlace).rgb, float(SHINE) / 100.0);
	outNormals = vec4(fold(normal), fold(normalize(fine)));
}
