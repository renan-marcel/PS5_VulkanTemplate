// Images as large as the picture that rays start from.
layout (set = 1, binding = 0) uniform sampler2D colors;
layout (set = 1, binding = 1) uniform sampler2D normals;
layout (set = 1, binding = 2) uniform sampler2D depths;

float straight(float depth)
{
	return room.lens.w / (depth + room.lens.z);
}

// The value of a smaller image for a pixel: from the neighbor most like it.
// `filled` leaves out those with nothing in the last number.
vec4 fitting(sampler2D small, ivec2 pixel, bool filled)
{
	ivec2 size = textureSize(depths, 0), small_size = textureSize(small, 0);
	if (size == small_size) {
		return texelFetch(small, pixel, 0);
	}
	float own = straight(texelFetch(depths, pixel, 0).r);
	vec2 at = (vec2(pixel) + 0.5) / vec2(size) * vec2(small_size) - 0.5;
	ivec2 corner = ivec2(floor(at));
	vec2 part = at - vec2(corner);
	vec4 sum = vec4(0.0);
	float all = 0.0;
	for (int i = 0; i < 4; i++) {
		ivec2 step_ = ivec2(i & 1, i >> 1);
		ivec2 other = clamp(corner + step_, ivec2(0), small_size - 1);
		float depth = straight(texelFetch(depths, stands_for(other, small_size, size), 0).r);
		vec2 near = mix(1.0 - part, part, vec2(step_));
		float weight = near.x * near.y / (0.001 + abs(depth - own) / own);
		vec4 value = texelFetch(small, other, 0);
		if (filled && value.a <= 0.0) {
			continue;
		}
		sum += value * weight;
		all += weight;
	}
	return sum / max(all, 1e-6);
}

vec4 fitting(sampler2D small, ivec2 pixel)
{
	return fitting(small, pixel, false);
}

vec3 shade(ivec2 pixel);

// The picture at the size of the screen, from its four nearest pixels.
vec3 enlarged(vec2 at)
{
	ivec2 size = textureSize(depths, 0);
	vec2 place = at * vec2(size) - 0.5;
	ivec2 corner = ivec2(floor(place));
	vec2 part = place - vec2(corner);
	vec3 sum = vec3(0.0);
	for (int i = 0; i < 4; i++) {
		ivec2 step_ = ivec2(i & 1, i >> 1);
		vec2 near = mix(1.0 - part, part, vec2(step_));
		float weight = near.x * near.y;
		if (weight > 0.001) {
			sum += shade(clamp(corner + step_, ivec2(0), size - 1)) * weight;
		}
	}
	return sum;
}
