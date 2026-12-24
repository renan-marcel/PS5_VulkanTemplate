#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

// A patch with a fixed number of squares, and a skirt around it that hides the
// gaps to others.
layout (push_constant) uniform Settings {
	uint squares; // In a row, and rows.
} settings;

layout (location = 0) in uint inPatch;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out float outParts;

void main()
{
	int wide = int(settings.squares) + 2, square = gl_VertexIndex / 6;
	const ivec2 corners[6] = ivec2[](ivec2(0, 0), ivec2(0, 1), ivec2(1, 1), ivec2(0, 0), ivec2(1, 1), ivec2(1, 0));
	ivec2 at = ivec2(square % wide, square / wide) + corners[gl_VertexIndex % 6] - 1;
	ivec2 inside = clamp(at, ivec2(0), ivec2(settings.squares));
	uint count = uint(scene.patches);
	vec2 number = vec2(inPatch % count, inPatch / count) + vec2(inside) / float(settings.squares);
	vec2 place = (number / scene.patches - 0.5) * scene.side;
	float drop = at == inside ? 0.0 : scene.side / scene.patches / float(settings.squares);
	outPosition = vec3(place.x, height_at(place) - drop, place.y);
	outParts = float(settings.squares);
	gl_Position = scene.projection * scene.view * vec4(outPosition, 1.0);
}
