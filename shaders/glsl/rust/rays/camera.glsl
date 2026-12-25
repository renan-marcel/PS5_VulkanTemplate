// Where the rays of a camera start, and where they go.
layout (set = 0, binding = 2) uniform Camera {
	mat4 view;       // From the camera to the world.
	mat4 projection; // From the picture to the camera.
	uvec4 flags;
} camera;

// The middle of a pixel.
void look(uvec2 pixel, uvec2 size, out vec3 origin, out vec3 direction)
{
	vec2 at = (vec2(pixel) + 0.5) / vec2(size) * 2.0 - 1.0;
	origin = camera.view[3].xyz;
	vec4 target = camera.projection * vec4(at, 1.0, 1.0);
	direction = mat3(camera.view) * normalize(target.xyz);
}
