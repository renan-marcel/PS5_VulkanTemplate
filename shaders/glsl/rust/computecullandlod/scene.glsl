layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 back;  // From the picture to the world.
	vec4 eye;
	vec4 light;
	float time;
} scene;
