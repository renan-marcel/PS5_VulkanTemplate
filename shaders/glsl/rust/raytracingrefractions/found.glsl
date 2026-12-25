// What a ray brings back, in 32 bytes.
struct Found {
	vec3 color;  // Of the surface, or what glass takes from light in each meter.
	float far;   // Less than zero if nothing was there.
	vec3 normal; // To the side of the ray.
	float side;  // 0 matte, 1 glass seen from outside, -1 from inside.
};
