// The station as it is now and as it was in the last frame. Lengths are meters,
// and Y points up.
#ifndef SCENE
#define SCENE 0
#endif

#define JOINTS 64
#define MOVERS 4
#define LAMPS 12

struct Rock {
	vec4 ball;
	vec4 half_box;
};

layout (set = SCENE, binding = 0) uniform Scene {
	mat4 projection;  // Moved by less than a pixel.
	mat4 view;
	mat4 all;         // From the world to the picture, not moved.
	mat4 all_before;
	mat4 maps[4];     // From the world to each shadow map.
	vec4 ends;        // How far from the camera each map goes.
	vec4 texels;      // Of the shadow maps, in meters.
	vec4 lens;
	vec4 eye;
	vec4 light;       // To the sun.
	vec4 sun;         // Its color, and the brightness of the screens.
	float time;
	float time_before;
	float detail;     // Added to the level of textures.
	uint maps_used;
	uint effects;     // Bits: occlusion, reflections, air, glow, sparks.
	uint shown;       // What the last pass shows.
	uint lamps_used;
	float sharp;
	vec4 lamps[LAMPS];        // Place, and in which part of the station.
	vec4 lamp_colors[LAMPS]; // And how bright they are by day.
	mat4 places[MOVERS];
	mat4 places_before[MOVERS];
	mat4 joints[JOINTS];
	mat4 joints_before[JOINTS];
} scene;
layout (set = SCENE, binding = 1) uniform sampler2DArrayShadow map;
layout (set = SCENE, binding = 2) uniform sampler2D plate;
layout (set = SCENE, binding = 3) uniform sampler2D planet;
layout (set = SCENE, binding = 4) uniform samplerCube stars;
layout (set = SCENE, binding = 5) readonly buffer Rocks { Rock rocks[]; };

const uint OCCLUSION = 1, REFLECTIONS = 2, AIR = 4, GLOW = 8, SPARKS = 16;
// Rays give the sun's shadows, what floors mirror, and light that bounces.
const uint RAY_SUN = 32, RAY_MIRRORS = 64, BOUNCES = 128;

// What a surface is, in the first number of a vertex's tangent.
const int PAINT = 0, METAL = 1, LAMP = 2, SCREEN = 3, CELLS = 4, FLOOR = 5, PLANET = 6, ROBOT = 7, STONE = 8;

// 0 is the first room, 1 the corridor, and 2 everything outside.
int part_of(vec3 place)
{
	if (abs(place.x) < 4.12 && place.y > -0.05 && place.y < 3.5 && place.z < 0.1 && place.z > -9.1) {
		return 0;
	}
	return abs(place.x) < 1.75 && place.y > -0.05 && place.y < 2.95 && place.z < 0.0 && place.z > -21.1 ? 1 : 2;
}
