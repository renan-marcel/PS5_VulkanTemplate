// What rays find in the station. They start at what the camera sees.
#define NO_RAYS
#include "../rays/room.glsl"
#include "../rays/seen.glsl"
#include "../rays/chance.glsl"
#define WORLD 1
#include "../rays/world.glsl"
#define SCENE 3
#include "scene.glsl"

// How much a number changes over a pixel, from how far the ray went.
float footprint;
#define SPREAD(at) (footprint * 4.0)
#define LOOK(picture, at) textureLod(picture, at, max(log2(footprint * 512.0), 0.0))
#include "surface.glsl"
#include "lit.glsl"

layout (local_size_x = 8, local_size_y = 8) in;

layout (set = 1, binding = 0) uniform accelerationStructureEXT solid;

layout (set = 2, binding = 0, rgba16f) writeonly uniform image2D result;
layout (set = 2, binding = 1) uniform sampler2D found_before; // By a way without rays.
layout (set = 2, binding = 2) uniform sampler2D surfaces;

layout (push_constant) uniform Load {
	uint how;  // Each shader has its own.
	uint turn; // Another number gives other rays.
};

// Where rays leave a surface. The planet is so far away that a step of its depth
// is a fifth of a meter, and that grows with the square.
vec3 leaving(Start from)
{
	return lifted(from) + from.normal * from.far * from.far * 2e-6;
}

// Whether nothing is in the way.
bool open_way(vec3 from, vec3 way, float far)
{
	rayQueryEXT ray;
	rayQueryInitializeEXT(ray, solid, gl_RayFlagsOpaqueEXT | gl_RayFlagsTerminateOnFirstHitEXT, 0xff, from, 0.0, way, far);
	while (rayQueryProceedEXT(ray)) {}
	return rayQueryGetIntersectionTypeEXT(ray, true) == gl_RayQueryCommittedIntersectionNoneEXT;
}

// The stars, as the picture shows them to a rough eye.
vec3 space(vec3 way)
{
	return pow(textureLod(stars, way, 1.0).rgb, vec3(1.4)) * 0.55;
}

// Light that comes back along a ray, and how far it came. `asked` leaves out
// the light of lamps, for places that asked them already.
vec3 light_along(vec3 from, vec3 way, bool asked, out float far)
{
	rayQueryEXT ray;
	rayQueryInitializeEXT(ray, solid, gl_RayFlagsOpaqueEXT, 0xff, from, 0.0, way, 1500.0);
	while (rayQueryProceedEXT(ray)) {}
	if (rayQueryGetIntersectionTypeEXT(ray, true) == gl_RayQueryCommittedIntersectionNoneEXT) {
		far = 1500.0;
		return space(way);
	}
	far = rayQueryGetIntersectionTEXT(ray, true);
	footprint = 0.001 + 0.001 * far;
	Thing thing = things[rayQueryGetIntersectionInstanceCustomIndexEXT(ray, true)];
	uint triangle = rayQueryGetIntersectionPrimitiveIndexEXT(ray, true);
	vec2 inside = rayQueryGetIntersectionBarycentricsEXT(ray, true);
	Corner here = corner(thing, triangle, inside);
	vec3 parts = vec3(1.0 - inside.x - inside.y, inside);
	uint first = 0;
	vec2 on = vec2(0.0);
	for (int i = 0; i < 3; i++) {
		first = (thing.vertex + indices.corners[thing.index + triangle * 3 + i]) * 14;
		on += vec2(vertices.numbers[first + 6], vertices.numbers[first + 7]) * parts[i];
	}
	int kind = materials[thing.material].kind == 0 ? int(vertices.numbers[first + 11] + 0.5) : ROBOT;
	vec3 normal = normalize((here.normal * rayQueryGetIntersectionWorldToObjectEXT(ray, true)).xyz);
	vec3 place = from + way * far;
	normal = dot(normal, way) > 0.0 ? -normal : normal;
	Paint found = paint(kind, here.color, on, vertices.numbers[first + 13], place, normal);
	if (kind == LAMP && asked) {
		return vec3(0.0);
	}
	float sun = max(dot(normal, scene.light.xyz), 0.0);
	if (sun > 0.0 && !open_way(place + normal * (0.002 + 0.0005 * far), scene.light.xyz, 200.0)) {
		sun = 0.0;
	}
	return lit(place, normal, normal, -way, vec4(found.color, found.shine), sun, 1.0, vec3(-1.0)) + found.glow;
}

// A way over a surface, more often where light counts more.
vec3 scattered(vec3 normal, vec2 two)
{
	vec3 side = normalize(cross(normal, abs(normal.y) < 0.9 ? vec3(0, 1, 0) : vec3(1, 0, 0)));
	vec2 flat_ = sqrt(two.x) * vec2(cos(two.y * 6.2831853), sin(two.y * 6.2831853));
	return side * flat_.x + cross(side, normal) * flat_.y + normal * sqrt(1.0 - two.x);
}

// The answer for a pixel of the result, which starts at `from`.
vec4 answer(ivec2 pixel, Start from);

void main()
{
	ivec2 pixel = ivec2(gl_GlobalInvocationID.xy), size = imageSize(result);
	if (any(greaterThanEqual(pixel, size))) {
		return;
	}
	Start from;
	imageStore(result, pixel, start(pixel, size, from) ? answer(pixel, from) : vec4(0.0));
}
