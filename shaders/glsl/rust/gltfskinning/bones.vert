#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (location = 0) flat out vec3 outColor;

// Eight triangles from one end over a square ring to the other.
void main()
{
	vec3 from = scene.bones[gl_InstanceIndex * 2].xyz;
	vec3 to = scene.bones[gl_InstanceIndex * 2 + 1].xyz;
	vec3 way = to - from;
	float size = max(length(way), 0.0001);
	vec3 front = way / size;
	vec3 side = normalize(cross(front, abs(front.x) > 0.7 ? vec3(0, 0, 1) : vec3(1, 0, 0)));
	vec3 up = cross(front, side);
	int face = gl_VertexIndex / 3;
	int corner = gl_VertexIndex % 3;
	bool far = face >= 4;
	vec3 place = far ? to : from;
	if (corner > 0) {
		int next = (corner == 1) != far ? 1 : 0;
		float angle = float((face & 3) + next) * 1.5707963;
		place = from + way * 0.18 + (side * cos(angle) + up * sin(angle)) * clamp(size * 0.13, 0.008, 0.035);
	}
	outColor = mix(vec3(0.95, 0.35, 0.10), vec3(1.0, 0.85, 0.30), float(face & 3) / 3.0);
	gl_Position = scene.projection * scene.view * vec4(place, 1.0);
}
