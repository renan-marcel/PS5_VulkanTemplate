
#include "../rays/room.glsl"
#include "../rays/seen.glsl"
#include "../rays/chance.glsl"
#include "../rays/bounce.glsl"
#define HIT_ONLY
#include "../raytracingreflections/hit.glsl"

layout (location = 0) rayPayloadEXT Hit found;

layout (set = 2, binding = 0, rgba16f) writeonly uniform image2D result;
// Everything since the last change.
layout (set = 2, binding = 1, rgba32f) uniform image2D sum;

layout (push_constant) uniform Load {
	uint paths;   // For each pixel.
	uint bounces;
	uint kept;    // Frames in the sum.
	uint seed;    // Another number gives other rays.
};

vec3 light(Start from, uint path);

void main()
{
	ivec2 pixel = ivec2(gl_LaunchIDEXT.xy);
	Start from;
	if (!start(pixel, ivec2(gl_LaunchSizeEXT.xy), from)) {
		imageStore(result, pixel, vec4(vec3(0.0), 1.0));
		return;
	}
	vec3 all_ = vec3(0.0);
	for (uint path = 0; path < paths; path++) {
		all_ += light(from, path);
	}
	all_ /= float(paths);
	if (kept > 0) {
		all_ += imageLoad(sum, pixel).rgb;
	}
	imageStore(sum, pixel, vec4(all_, 1.0));
	imageStore(result, pixel, vec4(all_ / float(kept + 1), 1.0));
}
