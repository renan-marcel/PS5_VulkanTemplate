// Lengths are meters. The land is a square around the origin.
layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	vec4 planes[6]; // Points inside are in front of all of them.
	vec4 eye;
	vec4 light;
	float side;     // Of the land.
	float height;   // Of its highest point.
	float patches;  // In a row, and rows.
	float zoom;     // Pixels of a meter that is a meter away.
	float target;   // Pixels between two vertices.
	float most;     // Parts that an edge can have.
	uint density;   // Whether colors show how many vertices there are.
} scene;
layout (set = 0, binding = 1) uniform sampler2D heights;

// The middle of the first texel is the corner of the land.
vec2 texel_at(vec2 place)
{
	vec2 size = vec2(textureSize(heights, 0));
	return ((place / scene.side + 0.5) * (size - 1.0) + 0.5) / size;
}

float height_at(vec2 place)
{
	return textureLod(heights, texel_at(place), 0.0).r * scene.height;
}
