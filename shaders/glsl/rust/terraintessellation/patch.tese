#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"

layout (quads, fractional_odd_spacing, ccw) in;

layout (location = 0) out vec3 outPosition;
layout (location = 1) out float outParts;

void main()
{
	// Two patches must find the same place at their common edge.
	precise vec2 place = mix(gl_in[0].gl_Position.xz, gl_in[2].gl_Position.xz, gl_TessCoord.xy);
	outPosition = vec3(place.x, height_at(place), place.y);
	outParts = max(gl_TessLevelInner[0], gl_TessLevelInner[1]);
	gl_Position = scene.projection * scene.view * vec4(outPosition, 1.0);
}
