#include "air.glsl"

layout (set = 0, binding = 0) uniform Air {
	mat4 view;
	mat4 maps[4];    // From the world to each shadow map, from the closest one.
	vec4 lens;
	vec4 eye;
	vec4 light;      // To the sun. The last is how much dust sends light on.
	vec4 sun;        // Colors.
	vec4 around;
	vec4 low;        // Only this box has dust.
	vec4 high;
	float density;   // How much light a meter of air catches.
	float reach;     // No ray is longer.
	uint steps;
	uint count;      // Of the maps.
} air;
layout (set = 0, binding = 1) uniform sampler2DArrayShadow map;
layout (set = 0, binding = 2) uniform sampler2D depths;
