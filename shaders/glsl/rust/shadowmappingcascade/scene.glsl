// What every stage reads. Lengths are meters, and Y points up.
#define MOST 4

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 maps[MOST];  // From the world to each shadow map.
	vec4 ends;        // How far from the camera each map goes.
	vec4 texels;      // Size of one pixel of each map in the world.
	vec4 light;
	vec4 eye;
	vec4 background;
	float near;
	uint count;       // Maps in use. None turns the shadows off.
	uint paint;       // Color each map.
} scene;
