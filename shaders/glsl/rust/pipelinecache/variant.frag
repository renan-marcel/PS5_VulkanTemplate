#version 460

// One program with many shapes. Each set of constants is code of its own to the driver.
layout (constant_id = 0) const uint KIND = 0;
layout (constant_id = 1) const uint LAYERS = 4;
layout (constant_id = 2) const uint SEED = 1;
layout (constant_id = 3) const uint TONE = 0;

layout (location = 0) in vec2 inAt;
layout (location = 0) out vec4 outColor;

float number(ivec2 at)
{
	uint value = uint(at.x) * 0x9e3779b1u ^ uint(at.y) * 0x85ebca77u ^ SEED * 0xc2b2ae3du;
	value = (value ^ value >> 15) * 0x2c1b3c6du;
	value = (value ^ value >> 12) * 0x297a2d39u;
	return float((value ^ value >> 15) >> 8) / 16777215.0;
}

float smoothNumber(vec2 at)
{
	ivec2 cell = ivec2(floor(at));
	vec2 part = smoothstep(0.0, 1.0, fract(at));
	return mix(mix(number(cell), number(cell + ivec2(1, 0)), part.x),
		mix(number(cell + ivec2(0, 1)), number(cell + ivec2(1, 1)), part.x), part.y);
}

float layered(vec2 at)
{
	float sum = 0.0, size = 0.5;
	for (uint i = 0; i < LAYERS; i++) {
		sum += size * smoothNumber(at);
		at = at * 2.0 + 17.0;
		size *= 0.5;
	}
	return sum;
}

void main()
{
	vec2 at = inAt * 4.0;
	float value;
	switch (KIND) {
	case 0: // Clouds.
		value = layered(at);
		break;
	case 1: // Wood.
		value = 0.5 + 0.5 * sin((length(at - 2.0) + layered(at)) * 12.0);
		break;
	case 2: // Marble.
		value = 0.5 + 0.5 * sin(at.x * 3.0 + layered(at * 1.5) * 9.0);
		break;
	default: // Scales.
		vec2 cell = at * 2.0;
		cell.x += 0.5 * mod(floor(cell.y), 2.0);
		value = smoothstep(0.55, 0.35, length(fract(cell) - 0.5)) * (0.4 + 0.6 * layered(at));
	}
	vec3 tones[4] = vec3[](vec3(0.35, 0.62, 0.95), vec3(0.93, 0.58, 0.28), vec3(0.45, 0.85, 0.55), vec3(0.82, 0.48, 0.88));
	outColor = vec4(mix(vec3(0.05, 0.06, 0.10), tones[TONE & 3], clamp(value, 0.0, 1.0)), 1.0);
}
