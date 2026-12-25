// The 36 corners of the triangles of a box, from -1 to 1. Seen from outside,
// they turn against the clock while Y points up.
vec3 box_corner(int index)
{
	const ivec2 corners[6] = ivec2[](ivec2(-1, -1), ivec2(1, -1), ivec2(1, 1),
		ivec2(-1, -1), ivec2(1, 1), ivec2(-1, 1));
	int side = index / 6;
	vec3 at = vec3(corners[index % 6], 1.0);
	// Three sides, then their opposites, which turn the other way.
	if (side >= 3) {
		at = vec3(-at.x, at.y, -1.0);
	}
	side %= 3;
	return side == 0 ? at : side == 1 ? at.zxy : at.yzx;
}
