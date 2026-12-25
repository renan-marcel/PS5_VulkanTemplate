// From 0 to 1, and the same on every GPU: a sine of large numbers is not.
float random(ivec2 at)
{
	uvec2 v = uvec2(at) * 1664525u + 1013904223u;
	v.x += v.y * 1664525u;
	v.y += v.x * 1664525u;
	v ^= v >> 16u;
	v.x += v.y * 1664525u;
	return float((v.x ^ (v.x >> 16u)) & 0xffffffu) / 16777216.0;
}

// Of numbers that count something, which rounding errors do not change.
float random(vec2 at)
{
	return random(ivec2(floor(at + 0.5)));
}
