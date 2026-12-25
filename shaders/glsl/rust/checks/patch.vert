#version 450
// One patch over the whole picture, or two that share the line in its middle.
layout (push_constant) uniform Settings {
	vec4 parts; // Of the first patch, of the common edge as each sees it, and of the second.
	uint pair;
} settings;

void main()
{
	const vec2 corners[4] = vec2[](vec2(0, 0), vec2(1, 0), vec2(1, 1), vec2(0, 1));
	vec2 at = corners[gl_VertexIndex % 4] * 2.0 - 1.0;
	if (settings.pair != 0) {
		at.x = at.x * 0.5 + (gl_VertexIndex < 4 ? -0.5 : 0.5);
	}
	gl_Position = vec4(at, 0.0, 1.0);
}
