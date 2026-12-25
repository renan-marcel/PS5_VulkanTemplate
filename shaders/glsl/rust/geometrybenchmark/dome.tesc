#version 460
#extension GL_GOOGLE_include_directive : require
#include "dome.glsl"

// Leave out what the camera does not see, and use fewer cells far away.
layout (constant_id = 0) const uint ADAPT = 0;

layout (vertices = 1) out;
layout (location = 0) flat in uint inObject[];
layout (location = 0) patch out uint outObject;

void main()
{
	uint lod = ADAPT != 0 ? choose(objects[inObject[0]].ball) : 0;
	// Zero removes the patch.
	float cells = lod < LODS ? float(CELLS[lod]) : 0.0;
	gl_TessLevelOuter[0] = cells;
	gl_TessLevelOuter[1] = cells;
	gl_TessLevelOuter[2] = cells;
	gl_TessLevelOuter[3] = cells;
	gl_TessLevelInner[0] = cells;
	gl_TessLevelInner[1] = cells;
	outObject = inObject[0];
}
