// What both stages read. Lengths are meters, and the wall is at z = 0.
layout (binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	vec4 light;
	vec4 eye;
	// Half of the wall's size, and meters per copy of the pictures.
	vec4 wall;
	float relief; // Meters from the top of the stones to the deepest place.
	float width;  // Pixels of the screen.
	uint method;
	uint shadow;
	uint split;
} scene;
