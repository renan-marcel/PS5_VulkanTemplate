#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "random.glsl"

layout (location = 0) out vec2 outCorner; // From -1 to 1, across and along the way.
layout (location = 1) out vec3 outColor;
layout (location = 2) out float outAway;

float random(float at)
{
	return random(vec2(at, 0.0));
}

vec3 place_at(vec3 way, float age)
{
	vec3 place = vec3(1.35, 2.45, -17.2) + way * age * 1.6;
	place.y -= 4.9 * age * age * 0.55;
	// They jump once from the floor.
	place.y = place.y < 0.02 ? 0.02 + (0.02 - place.y) * 0.3 : place.y;
	return place;
}

// Sparks fall from a broken cable at the corridor's roof, in bursts.
void main()
{
	const vec2 corners[6] = vec2[](vec2(-1, -1), vec2(1, -1), vec2(1, 1), vec2(-1, -1), vec2(1, 1), vec2(-1, 1));
	float own = float(gl_InstanceIndex);
	float age = fract(scene.time * 0.9 + random(own) * 0.35) / 0.9;
	float round_of = floor(scene.time * 0.9 + random(own) * 0.35);
	vec3 way = vec3(random(own + round_of * 7.0) - 0.8, random(own + 3.0 + round_of) - 0.3, random(own + 5.0 + round_of * 3.0) - 0.5);
	vec3 seen = vec3(scene.view * vec4(place_at(way, age), 1.0));
	// It is as long as its way in a short time.
	vec3 last = vec3(scene.view * vec4(place_at(way, max(age - 0.025, 0.0)), 1.0));
	outCorner = corners[gl_VertexIndex];
	float life = clamp(1.0 - age * 1.1, 0.0, 1.0);
	outColor = mix(vec3(1.0, 0.30, 0.05), vec3(1.0, 0.90, 0.60), life) * life;
	vec2 along = seen.xy - last.xy;
	along = dot(along, along) > 1e-8 ? normalize(along) : vec2(0.0, 1.0);
	seen = outCorner.y < 0.0 ? last : seen;
	seen.xy += (along * outCorner.y + vec2(-along.y, along.x) * outCorner.x) * 0.006;
	outAway = -seen.z;
	// The picture of many frames does not move with each frame.
	gl_Position = vec4(seen.xy * scene.lens.xy, seen.z * scene.lens.z + scene.lens.w, -seen.z);
}
