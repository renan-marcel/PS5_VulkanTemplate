#include "../ssao/lens.glsl"

// How far along the camera's axis the surface of a pixel is.
float away_of(float depth, vec4 lens)
{
	return depth >= 1.0 ? 1e4 : lens.w / (depth + lens.z);
}

// The small image at this place of the picture, from points that are as far
// away as this one.
vec4 air_at(sampler2D air, sampler2D depths, vec2 at, float away, vec4 lens)
{
	ivec2 small = textureSize(air, 0), size = textureSize(depths, 0);
	at = at * vec2(small) - 0.5;
	ivec2 corner = ivec2(floor(at));
	vec2 part = at - vec2(corner);
	vec4 sum = vec4(0.0);
	float weights = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 step = ivec2(i & 1, i >> 1);
		ivec2 other = clamp(corner + step, ivec2(0), small - 1);
		float there = away_of(texelFetch(depths, stands_for(other, small, size), 0).r, lens);
		vec2 close = mix(1.0 - part, part, vec2(step));
		// Even if none is, the closest one counts most.
		float weight = (close.x * close.y + 0.01) / (0.02 + abs(there - away) / away);
		sum += texelFetch(air, other, 0) * weight;
		weights += weight;
	}
	return sum / weights;
}
