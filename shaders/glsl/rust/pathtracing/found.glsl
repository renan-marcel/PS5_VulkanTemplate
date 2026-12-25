const uint MATTE = 0, METAL = 1, GLASS = 2, LAMP = 3;

struct Found {
	vec3 color;
	float far;    // Less than zero if there is nothing.
	vec3 normal;  // Toward the ray.
	uint kind;
	float number; // How rough metal is, or the index of glass.
	bool inside;  // The ray came from behind the surface.
};
