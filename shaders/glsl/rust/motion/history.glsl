// How far a depth is from the camera. `lens` is that of the projection.
float away_of(float depth, vec4 lens)
{
	return depth >= 1.0 ? 1e6 : lens.w / (depth + lens.z);
}

// Whether the last frame shows a surface that was at this place of the picture,
// this far away. `shift` is how much more that frame was moved than
// this one, in its pixels.
bool known(sampler2D depths, vec2 at, float was, vec2 shift, vec4 lens)
{
	// Behind the camera, or not a number.
	if (!(was > 0.0 && all(greaterThanEqual(at, vec2(0.0))) && all(lessThanEqual(at, vec2(1.0))))) {
		return false;
	}
	ivec2 size = textureSize(depths, 0);
	ivec2 corner = ivec2(floor(at * vec2(size) + shift - 0.5));
	// Edges are never exactly at the same pixels, and the ground far away goes
	// back by meters from one pixel to the next one.
	float first = 1e6, last = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 pixel = clamp(corner + ivec2(i & 1, i >> 1), ivec2(0), size - 1);
		float away = away_of(texelFetch(depths, pixel, 0).r, lens);
		first = min(first, away);
		last = max(last, away);
	}
	float slack = 0.02 * was + 0.005;
	return was >= first - slack && was <= last + slack;
}
