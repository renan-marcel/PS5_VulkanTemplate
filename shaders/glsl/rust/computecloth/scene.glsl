layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 map; // From the world to the shadow map.
	vec4 light;
	vec4 eye;
	vec4 background;
	float texel;
} scene;
