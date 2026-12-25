#version 460

layout (push_constant) uniform Tile {
	vec4 area; // Left, top, right and bottom on the screen, from -1 to 1.
};

layout (location = 0) out vec2 outAt;

void main()
{
	const vec2 corners[6] = vec2[](vec2(0, 0), vec2(1, 0), vec2(0, 1), vec2(0, 1), vec2(1, 0), vec2(1, 1));
	outAt = corners[gl_VertexIndex];
	gl_Position = vec4(mix(area.xy, area.zw, outAt), 0.0, 1.0);
}
