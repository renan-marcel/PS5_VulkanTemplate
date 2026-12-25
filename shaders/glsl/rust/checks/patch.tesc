#version 450
layout (vertices = 4) out;

layout (push_constant) uniform Settings {
	vec4 parts;
	uint pair;
} settings;

void main()
{
	gl_out[gl_InvocationID].gl_Position = gl_in[gl_InvocationID].gl_Position;
	if (gl_InvocationID == 0) {
		bool second = gl_PrimitiveID > 0;
		float own = second ? settings.parts.w : settings.parts.x;
		gl_TessLevelOuter[0] = second ? settings.parts.z : own;
		gl_TessLevelOuter[1] = own;
		gl_TessLevelOuter[2] = !second && settings.pair != 0 ? settings.parts.y : own;
		gl_TessLevelOuter[3] = own;
		gl_TessLevelInner[0] = own;
		gl_TessLevelInner[1] = own;
	}
}
