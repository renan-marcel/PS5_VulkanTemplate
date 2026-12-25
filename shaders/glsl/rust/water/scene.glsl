// Lengths are meters, and still water is at y = 0.
layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 mirrored; // The same view of the world under the water.
	mat4 back;     // From the picture to the world, for both views.
	mat4 mirrored_back;
	vec4 eye;
	vec4 light;
	vec4 lens;       // Four numbers of the projection.
	vec4 impacts[4]; // Where something fell into the water, and when.
	vec2 size;       // Of the picture, in pixels.
	float time;
	float strength;  // Of the waves.
	uint only;       // For checks: 1 shows only the reflection, 2 what is under water.
} scene;
