#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (constant_id = 0) const float BLOCK = 24.0; // From street to street.
layout (constant_id = 1) const float STREET = 4.0; // Half of one.

layout (location = 0) in vec3 inWay;

layout (location = 0) out vec4 outColor;

float line(float at, float half_, float wide)
{
	return clamp((half_ - abs(at)) / wide + 0.5, 0.0, 1.0);
}

// The sky, and the ground with its streets.
void main()
{
	vec3 way = normalize(inWay);
	float away = way.y < -1e-5 ? scene.eye.y / -way.y : 1e9;
	vec3 place = scene.eye.xyz + way * away;
	vec2 wide = max(fwidth(place.xz), vec2(1e-4));
	if (away > 5000.0) {
		gl_FragDepth = 1.0;
		outColor = vec4(haze(way), 1.0);
		return;
	}
	vec4 at = scene.projection * scene.view * vec4(place, 1.0);
	gl_FragDepth = clamp(at.z / at.w, 0.0, 1.0);
	// From the middle of the closest street.
	vec2 off = (fract(place.xz / BLOCK + 0.5) - 0.5) * BLOCK;
	vec2 road = vec2(line(off.x, STREET - 1.2, wide.x), line(off.y, STREET - 1.2, wide.y));
	vec3 color = mix(vec3(0.46, 0.45, 0.43), vec3(0.17, 0.17, 0.18), max(road.x, road.y));
	vec2 marks = vec2(line(off.x, 0.08, wide.x) * step(0.5, fract(place.z / 4.0)) * (1.0 - road.y),
		line(off.y, 0.08, wide.y) * step(0.5, fract(place.x / 4.0)) * (1.0 - road.x));
	color = mix(color, vec3(0.85, 0.82, 0.70), max(marks.x, marks.y) * exp(-away / 60.0));
	outColor = vec4(outside(color, vec3(0.0, 1.0, 0.0), place, 0.0), 1.0);
}
