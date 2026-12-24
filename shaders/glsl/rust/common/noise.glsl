// For whole numbers. Integers give the same on every GPU, unlike sin.
float random(vec2 place)
{
	uvec2 v = uvec2(ivec2(place)) * uvec2(1597334677u, 3812015801u);
	uint n = (v.x ^ v.y) * 1597334677u;
	return float((n ^ (n >> 15)) >> 8) / 16777215.0;
}

float noise(vec2 place)
{
	vec2 corner = floor(place), part = fract(place);
	part = part * part * (3.0 - 2.0 * part);
	return mix(mix(random(corner), random(corner + vec2(1, 0)), part.x),
		mix(random(corner + vec2(0, 1)), random(corner + vec2(1, 1)), part.x), part.y);
}
