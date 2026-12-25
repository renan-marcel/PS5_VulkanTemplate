#version 460

// A box of 36 corners that no buffer holds.
layout (push_constant) uniform Draw {
	mat4 view;
	vec4 place; // The middle, and half of the side.
	vec4 look;  // The color, and the turn.
} draw;

layout (location = 0) out vec3 outNormal;
layout (location = 1) out vec3 outColor;
layout (location = 2) out vec2 outAt;

void main()
{
	const vec2 corners[6] = vec2[](vec2(-1, -1), vec2(1, -1), vec2(-1, 1), vec2(-1, 1), vec2(1, -1), vec2(1, 1));
	int face = gl_VertexIndex / 6;
	vec2 at = corners[gl_VertexIndex % 6];
	float side = (face & 1) == 0 ? 1.0 : -1.0;
	int axis = face >> 1;
	vec3 normal = vec3(0.0), corner;
	normal[axis] = side;
	corner[axis] = side;
	corner[(axis + 1) % 3] = at.x;
	corner[(axis + 2) % 3] = at.y;
	float s = sin(draw.look.w), c = cos(draw.look.w);
	mat3 turn = mat3(c, 0.0, -s, 0.0, 1.0, 0.0, s, 0.0, c);
	outNormal = turn * normal;
	outColor = draw.look.rgb;
	outAt = at;
	gl_Position = draw.view * vec4(turn * corner * draw.place.w + draw.place.xyz, 1.0);
}
