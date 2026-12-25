// What a surface mirrors, for both ways to trace a ray.
#include "../rays/room.glsl"
#include "../rays/seen.glsl"
#include "../rays/chance.glsl"
#define LIT 2
#define HEAVEN 1
#define MAP 2
#include "../rays/lit.glsl"

layout (set = 2, binding = 0, rgba16f) writeonly uniform image2D picture;
// The last number is how much a surface shines.
layout (set = 2, binding = 3) uniform sampler2D surfaces;
// What the picture itself had to say, multiplied by the last number.
layout (set = 2, binding = 4) uniform sampler2D found_before;

layout (push_constant) uniform Load {
	uint rays;
	uint turns; // How often light may turn on its way.
	uint gaps;  // Only trace where the picture had no answer.
	uint sharp; // As if everything was smooth.
	uint seed;  // Another number gives other rays.
};

struct Hit {
	vec3 color;
	float far; // Less than zero if there is nothing.
	vec3 normal;
	float shine;
};

Hit hit(vec3 from, vec3 way);

// One over the meters to what the rays of this pixel hit first, on average.
float nearness = 0.0;

vec3 follow(vec3 from, vec3 way)
{
	vec3 sum = vec3(0.0), left = vec3(1.0);
	for (uint turn = 1; ; turn++) {
		Hit at = hit(from, way);
		if (turn == 1 && at.far > 0.0) {
			nearness += 1.0 / max(at.far, 0.001);
		}
		if (at.far < 0.0) {
			return sum + left * heaven_at(way, 0.0);
		}
		vec3 place = from + way * at.far;
		vec3 light = lit(place, at.normal, at.color);
		if (at.shine <= 0.0) {
			return sum + left * light;
		}
		vec3 next = reflect(way, at.normal);
		if (turn >= turns) {
			return sum + left * with_mirrored(light, heaven_at(next, rough_of(at.shine)), at.color, at.shine, way, at.normal);
		}
		sum += left * with_mirrored(light, vec3(0.0), at.color, at.shine, way, at.normal);
		left *= with_mirrored(vec3(0.0), vec3(1.0), at.color, at.shine, way, at.normal);
		from = place + at.normal * 0.004;
		way = next;
	}
}

vec4 mirrored(ivec2 pixel, ivec2 size)
{
	Start from;
	if (!start(pixel, size, from)) {
		return vec4(0.0);
	}
	float shine = texelFetch(surfaces, stands_for(pixel, size, textureSize(surfaces, 0)), 0).a;
	if (shine <= 0.0) {
		return vec4(0.0);
	}
	vec4 known = vec4(0.0);
	if (gaps != 0) {
		known = texelFetch(found_before, stands_for(pixel, size, textureSize(found_before, 0)), 0);
		if (known.a > 0.99) {
			return known;
		}
	}
	vec3 straight = reflect(normalize(from.place - room.back[3].xyz), from.fine);
	float rough = sharp != 0 ? 0.0 : rough_of(shine);
	vec3 side = normalize(cross(straight, abs(straight.y) < 0.9 ? vec3(0, 1, 0) : vec3(1, 0, 0)));
	vec3 up = cross(side, straight), origin = lifted(from), sum = vec3(0.0);
	uint count = rough > 0.0 ? rays : 1;
	for (uint i = 0; i < count; i++) {
		vec2 at = chance(uvec2(pixel), i, seed);
		vec2 moved = sqrt(at.x) * rough * vec2(cos(at.y * 6.2831853), sin(at.y * 6.2831853));
		vec3 way = normalize(straight + side * moved.x + up * moved.y);
		sum += follow(origin, dot(way, from.normal) > 0.0 ? way : straight);
	}
	nearness /= float(count);
	return vec4(sum / float(count) * (1.0 - known.a) + known.rgb, 1.0);
}
