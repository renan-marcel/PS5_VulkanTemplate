#include "scene.glsl"
#include "../air/air.glsl"

layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D glows;
layout (set = 1, binding = 3) uniform sampler2D motions;
layout (set = 1, binding = 4) uniform sampler2D depths;
layout (set = 1, binding = 5) uniform sampler2D occlusion;
// What rays found, if they were asked.
layout (set = 1, binding = 6) uniform sampler2D ray_sun;
layout (set = 1, binding = 7) uniform sampler2D ray_bounces;

layout (location = 0) in vec2 inAt;

vec3 to_world(vec3 way)
{
	return way * mat3(scene.view);
}
