#version 450
#extension GL_GOOGLE_include_directive : require
#include "scene.glsl"
#include "../ssao/lens.glsl"

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;
layout (location = 4) flat in vec2 inKind;
layout (location = 5) in vec4 inNow;
layout (location = 6) in vec4 inBefore;

layout (location = 0) out vec4 outColor;   // The last is how much it shines.
layout (location = 1) out vec4 outNormals; // Of the side, and with its bumps.
layout (location = 2) out vec4 outGlow;    // A fourth of its own light.
layout (location = 3) out vec2 outMotion;
layout (location = 4) out float outWas;

// How much of a pixel is in a line around whole numbers.
float line(float at, float width)
{
	float pixel = max(fwidth(at) * exp2(scene.detail), 1e-5);
	float away = abs(fract(at + 0.5) - 0.5);
	return clamp((width - away) / pixel + 0.5, 0.0, 1.0) * min(width * 2.0 / pixel + 0.2, 1.0);
}

float random(vec2 at)
{
	return fract(sin(dot(at, vec2(12.9898, 78.233))) * 43758.5453);
}

// A display with graphs and rows, which change a few times each second.
vec3 display(vec2 at, float own)
{
	vec3 tint = mix(vec3(0.10, 0.75, 1.0), vec3(1.0, 0.62, 0.15), step(0.5, fract(own * 0.37)));
	vec3 color = tint * 0.06;
	color += tint * 0.10 * max(line(at.x * 12.0, 0.04), line(at.y * 8.0, 0.04));
	float wave = 0.62 + 0.16 * sin(at.x * 9.0 + scene.time * 2.0 + own) * cos(at.x * 4.0 - scene.time * 0.7);
	color += tint * smoothstep(0.02, 0.005, abs(1.0 - at.y - wave)) * step(at.x, 0.62);
	vec2 row = vec2(at.x * 1.0, at.y * 16.0);
	float length_of = 0.70 + 0.24 * random(vec2(floor(row.y), own + floor(scene.time * 1.5 + random(vec2(own, floor(row.y))))));
	color += tint * 0.8 * step(0.68, at.x) * step(at.x, length_of) * step(0.35, fract(row.y)) * step(fract(row.y), 0.7);
	float bar = floor(at.x * 20.0);
	float high = 0.05 + 0.18 * random(vec2(bar, own + floor(scene.time * 3.0)));
	color += tint * 0.55 * step(1.0 - at.y, high) * step(0.2, fract(at.x * 20.0)) * step(at.x, 0.62);
	return color;
}

void main()
{
	vec3 color = inColor, glow = vec3(0.0), normal = normalize(inNormal), fine = normal;
	float shine = 0.0;
	int kind = int(inKind.x + 0.5);
	if (kind == PAINT) {
		// Panels with gaps, which are a little darker or brighter.
		vec2 at = inPlace / vec2(1.2, 0.8);
		at.x += 0.5 * mod(floor(at.y), 2.0);
		float gap = max(line(at.x, 0.008), line(at.y, 0.012));
		color *= (0.92 + 0.10 * random(floor(at + 0.5))) * (1.0 - 0.65 * gap);
		shine = 0.10;
	} else if (kind == METAL) {
		vec3 steel = texture(plate, inPlace * 0.6, scene.detail).rgb;
		color *= 0.35 + 1.1 * steel;
		shine = 0.30;
	} else if (kind == LAMP) {
		glow = color;
		// White ones are the room's and the corridor's lamps.
		if (min(color.r, min(color.g, color.b)) > 0.8) {
			glow *= scene.lamp_colors[0].rgb / max(scene.lamp_colors[0].a, 1e-4);
		}
		color = vec3(0.0);
	} else if (kind == SCREEN) {
		glow = display(inPlace, inKind.y) * scene.sun.a;
		color = vec3(0.02);
		shine = 0.25;
	} else if (kind == CELLS) {
		vec2 at = inPlace * 1.6;
		float gap = max(line(at.x, 0.04), line(at.y, 0.04));
		color = mix(vec3(0.02, 0.05, 0.16), vec3(0.50, 0.52, 0.56), gap);
		shine = mix(0.6, 0.1, gap);
	} else if (kind == FLOOR) {
		vec2 at = inPlace / 0.9;
		float gap = max(line(at.x, 0.012), line(at.y, 0.012));
		color *= (0.95 + 0.07 * random(floor(at + 0.5))) * (1.0 - 0.7 * gap);
		shine = 0.55 * (1.0 - gap);
	} else if (kind == PLANET) {
		color = texture(planet, inPlace, scene.detail).rgb;
		// The lava has light of its own, and the air a thin blue border.
		glow = color * smoothstep(0.45, 0.95, color.r - color.b) * 0.35;
		float rim = 1.0 - abs(dot(normal, normalize(scene.eye.xyz - inPosition)));
		glow += vec3(0.20, 0.42, 0.95) * pow(rim, 5.0) * max(dot(normal, scene.light.xyz) + 0.15, 0.0) * 1.2;
	} else if (kind == ROBOT) {
		// Only the eyes are this blue.
		glow = inColor.b > 0.95 && inColor.r < 0.5 ? inColor * 0.8 : vec3(0.0);
		shine = 0.20;
	} else {
		// Stone with fine grain.
		float grain = random(floor(inPosition.xz * 9.0) + floor(inPosition.y * 9.0));
		color *= 0.85 + 0.3 * grain * exp2(-min(length(inPosition - scene.eye.xyz) * 0.05, 9.0));
	}
	outColor = vec4(color, shine);
	outNormals = vec4(fold(mat3(scene.view) * normal), fold(mat3(scene.view) * fine));
	outGlow = vec4(glow * 0.25 * (kind == LAMP ? 3.0 : 1.0), 1.0);
	outMotion = (inBefore.xy / inBefore.w - inNow.xy / inNow.w) * 0.5;
	outWas = inBefore.w;
}
