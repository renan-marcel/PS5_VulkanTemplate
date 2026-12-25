layout (location = 0) flat in vec3 inColor;
layout (location = 1) in vec2 inAt;
layout (location = 2) flat in uint inTile;
layout (location = 0) out vec4 outColor;

void paint(vec3 color)
{
	bool edge = max(abs(inAt.x), abs(inAt.y)) > 0.8;
	outColor = vec4(edge ? color * 0.4 : color, 1.0);
}
