// What a ray brings back.
struct Found {
	vec3 light;   // Also without the sun.
	float far;    // Less than zero if nothing was there.
	vec3 sunlight;
	uint id;
	vec3 normal;
	float pad;
	vec3 mirror;  // How much of the light from the other side it gives back.
};
