// What a smooth surface between two clear materials does with light.

struct Split {
	float mirrored; // The rest goes through.
	vec3 through;   // Zero if nothing does.
};

// `normal` points to the side that the light comes from. `ratio` is the index of
// that side divided by the index of the other.
Split split(vec3 way, vec3 normal, float ratio)
{
	// Never zero, so that nothing here divides by it.
	float near = clamp(-dot(way, normal), 1e-4, 1.0);
	// The square of the cosine on the other side. With equal indices it is exact.
	float square = (1.0 - ratio * ratio) + ratio * ratio * near * near;
	if (square <= 0.0) {
		return Split(1.0, vec3(0.0));
	}
	float far = sqrt(square);
	// Light that swings across the plane of the ray, and along it.
	float across = (ratio * near - far) / (ratio * near + far);
	float along = (ratio * far - near) / (ratio * far + near);
	vec3 through = normalize(way * ratio + normal * (ratio * near - far));
	return Split((across * across + along * along) * 0.5, through);
}
