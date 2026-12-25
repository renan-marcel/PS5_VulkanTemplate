layout (push_constant) uniform Tile {
	vec4 area;      // Left, top, right and bottom on the screen, from -1 to 1.
	vec2 middle;    // Of the part of the picture that is shown.
	vec2 span;
	float level;
	float exposure;
	uint kind;      // Color, alpha, one value, normals or light.
	uint way;       // The picture, or how it differs from the original.
} tile;
