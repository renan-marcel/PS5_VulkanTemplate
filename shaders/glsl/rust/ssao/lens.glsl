// Between the depth of a pixel and its place as the camera sees it. `lens` has
// four numbers of the projection: the scales of x and y, and what makes the
// depth. The camera looks along -Z.

// Where a pixel with this depth is. `at` goes from 0 to 1 over the picture.
vec3 place_of(vec2 at, float depth, vec4 lens)
{
	float z = -lens.w / (depth + lens.z);
	return vec3((at * 2.0 - 1.0) / lens.xy * -z, z);
}

vec2 at_of(vec3 place, vec4 lens)
{
	return place.xy * lens.xy / -place.z * 0.5 + 0.5;
}

// Directions as two numbers, folded over an octahedron.
vec2 fold(vec3 way)
{
	way /= abs(way.x) + abs(way.y) + abs(way.z);
	vec2 other = (1.0 - abs(way.yx)) * mix(vec2(-1.0), vec2(1.0), greaterThanEqual(way.xy, vec2(0.0)));
	return way.z >= 0.0 ? way.xy : other;
}

vec3 unfold(vec2 folded)
{
	vec3 way = vec3(folded, 1.0 - abs(folded.x) - abs(folded.y));
	float under = max(-way.z, 0.0);
	way.xy -= mix(vec2(-under), vec2(under), greaterThanEqual(way.xy, vec2(0.0)));
	return normalize(way);
}

// The pixel of a large image that stands for one of a small image.
ivec2 stands_for(ivec2 small, ivec2 small_size, ivec2 size)
{
	return min(ivec2((vec2(small) + 0.5) / vec2(small_size) * vec2(size)), size - 1);
}
