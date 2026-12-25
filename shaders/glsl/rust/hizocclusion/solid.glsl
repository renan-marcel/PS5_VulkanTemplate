// Boxes that are surely as large as they look, for finding what they hide.
layout (push_constant) uniform Settings {
	mat4 all;
	vec4 eye;    // The last is the width of a pixel, where the picture has two.
	vec4 front;  // The way through the middle, one unit deep, and the height.
	vec4 right;  // The last is where the camera starts to see.
	vec4 up;     // The last is a number of the projection.
} settings;
