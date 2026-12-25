// A flat square with a color, a turn and the number of a texture.
struct Object {
	vec4 place; // The middle on the screen, half of the width, and the turn.
	vec4 look;  // The color, and the texture.
};

layout (location = 0) flat out vec3 outColor;
layout (location = 1) out vec2 outAt;
layout (location = 2) flat out uint outTile;

void show(Object object)
{
	const vec2 corners[6] = vec2[](vec2(-1, -1), vec2(1, -1), vec2(-1, 1), vec2(-1, 1), vec2(1, -1), vec2(1, 1));
	vec2 at = corners[gl_VertexIndex];
	float s = sin(object.place.w), c = cos(object.place.w);
	vec2 turned = vec2(at.x * c - at.y * s, at.x * s + at.y * c) * object.place.z;
	outColor = object.look.rgb;
	outAt = at;
	outTile = uint(object.look.w + 0.5);
	gl_Position = vec4(object.place.xy + turned * vec2(1.0, 16.0 / 9.0), 0.0, 1.0);
}
