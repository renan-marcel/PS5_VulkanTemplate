#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (vertices = 4) out;

// Both patches of an edge must get the same, so nothing else matters here than
// its two ends.
float parts(vec2 from, vec2 to)
{
	vec2 middle = (from + to) * 0.5;
	float away = max(distance(scene.eye.xyz, vec3(middle.x, height_at(middle), middle.y)), 0.5);
	return clamp(distance(from, to) * scene.zoom / away / scene.target, 1.0, scene.most);
}

bool seen(vec2 middle, float size)
{
	// Its lowest and its highest place, at some points and with some room.
	float low = 1e9, high = -1e9;
	for (int i = 0; i < 9; i++) {
		float height = height_at(middle + vec2(i % 3 - 1, i / 3 - 1) * size * 0.5);
		low = min(low, height);
		high = max(high, height);
	}
	vec3 ball = vec3(middle.x, (low + high) * 0.5, middle.y);
	float radius = length(vec2(size * 0.7072, (high - low) * 0.5)) + size * 0.3;
	for (int i = 0; i < 6; i++) {
		if (dot(scene.planes[i], vec4(ball, 1.0)) < -radius) {
			return false;
		}
	}
	return true;
}

void main()
{
	gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
	if (gl_InvocationID != 0) {
		return;
	}
	vec2 a = gl_in[0].gl_Position.xz, b = gl_in[1].gl_Position.xz;
	vec2 c = gl_in[2].gl_Position.xz, d = gl_in[3].gl_Position.xz;
	bool wanted = seen((a + c) * 0.5, b.x - a.x);
	gl_TessLevelOuter[0] = wanted ? parts(a, d) : 0.0;
	gl_TessLevelOuter[1] = wanted ? parts(a, b) : 0.0;
	gl_TessLevelOuter[2] = wanted ? parts(b, c) : 0.0;
	gl_TessLevelOuter[3] = wanted ? parts(d, c) : 0.0;
	gl_TessLevelInner[0] = max(gl_TessLevelOuter[1], gl_TessLevelOuter[3]);
	gl_TessLevelInner[1] = max(gl_TessLevelOuter[0], gl_TessLevelOuter[2]);
}
