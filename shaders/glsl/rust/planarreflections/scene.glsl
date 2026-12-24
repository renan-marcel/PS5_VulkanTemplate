// What every stage reads. Lengths are meters, and the floor is at y = 0.
layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	// The same view of the world under the floor.
	mat4 mirrored;
	vec4 eye;
	vec4 light;
	vec4 background;
	float side;   // Half of the floor.
	uint mirror;  // Whether the floor shows the other picture.
	uint perfect; // Nothing else than the other picture.
} scene;
