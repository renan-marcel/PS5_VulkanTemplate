#version 450
layout (quads, equal_spacing, ccw) in;

layout (push_constant) uniform Settings {
	vec4 parts;
	uint pair;
} settings;

layout (location = 0) out vec2 outWave;

void main()
{
	vec2 at = mix(gl_in[0].gl_Position.xy, gl_in[2].gl_Position.xy, gl_TessCoord.xy);
	if (settings.pair != 0 && at.x == 0.0) {
		// A curve that only fits if both have the same vertices.
		at.x = 0.15 * sin(at.y * 7.0);
	}
	// One vertex black, the next one bright, so the picture shows each.
	outWave = mod(round(gl_TessCoord.xy * settings.parts.x), 2.0);
	gl_Position = vec4(at, 0.0, 1.0);
}
