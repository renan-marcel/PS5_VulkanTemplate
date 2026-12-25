#version 450
#extension GL_GOOGLE_include_directive : require
#include "../common/box.glsl"

struct Object {
	vec4 ball;
	vec4 size;
};
layout (set = 0, binding = 0) readonly buffer Objects { Object objects[]; };

layout (push_constant) uniform Settings { mat4 all; } settings;

layout (location = 0) flat out uint outId;

void main()
{
	Object object = objects[gl_InstanceIndex];
	outId = gl_InstanceIndex + 1;
	vec3 at = object.ball.xyz + box_corner(gl_VertexIndex) * object.size.xyz;
	gl_Position = settings.all * vec4(at, 1.0);
}
