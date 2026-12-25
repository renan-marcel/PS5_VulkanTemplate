// Points that look random, and are the same in every run. Integers give the same
// on every GPU.
uint stir(uint v)
{
	v = (v ^ 61u) ^ (v >> 16);
	v *= 9u;
	v ^= v >> 4;
	v *= 0x27d4eb2du;
	return v ^ (v >> 15);
}

// Each pixel starts at its own point. The next ones fill the square evenly.
vec2 chance(uvec2 pixel, uint at, uint turn)
{
	uint x = stir(pixel.x + stir(pixel.y + stir(turn)));
	uvec2 start = uvec2(x, stir(x));
	// The steps are those of the plastic number.
	uvec2 point = start + at * uvec2(3242174889u, 2447445414u);
	return vec2(point >> 8) / 16777216.0;
}
