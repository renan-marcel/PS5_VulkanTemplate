// Everything as it is now and as it was in the last frame. Lengths are meters,
// and Y points up.
#define JOINTS 64
#define MOVERS 4

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;  // Moved by less than a pixel.
	mat4 view;
	mat4 map;         // From the world to the shadow map.
	mat4 all;         // From the world to the picture, not moved.
	mat4 all_before;
	vec4 light;
	vec4 eye;
	vec4 lens;
	float time;
	float time_before;
	float texel;      // Of the shadow map, in meters.
	float detail;     // Added to the level of textures.
	mat4 places[MOVERS];
	mat4 places_before[MOVERS];
	mat4 joints[JOINTS];
	mat4 joints_before[JOINTS];
} scene;
