#version 450
#extension GL_GOOGLE_include_directive : require
#include "solid.glsl"
#include "../common/box.glsl"

struct Object {
	vec4 ball;
	vec4 size;
};
layout (set = 0, binding = 0) readonly buffer Objects { Object objects[]; };

layout (location = 0) flat out vec3 outMiddle;
layout (location = 1) flat out vec3 outSize;

void main()
{
	Object object = objects[gl_InstanceIndex];
	outMiddle = object.ball.xyz;
	outSize = object.size.xyz;
	gl_Position = settings.all * vec4(outMiddle + box_corner(gl_VertexIndex) * outSize, 1.0);
}
