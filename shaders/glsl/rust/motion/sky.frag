#version 450
#extension GL_GOOGLE_include_directive : require
#include "surface.glsl"

layout (location = 0) in vec3 inWay;

void main()
{
	outColor = vec4(haze(normalize(inWay)), 1.0);
	// Too far away for steps of the camera to matter, but not for its turns.
	moved(scene.all * vec4(inWay, 0.0), scene.all_before * vec4(inWay, 0.0));
	outWas = outWas > 0.0 ? 1e6 : -1.0;
}
