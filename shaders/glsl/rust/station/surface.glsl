// What surfaces look like. A shader says first how it knows the size of a pixel:
// SPREAD(at) is how much a number changes from one pixel to the next, and
// LOOK(picture, at) reads a texture.

struct Paint {
	vec3 color;
	float shine;
	vec3 glow; // Light of its own.
};

// How much of a pixel is in a line around whole numbers.
float line(float at, float width)
{
	float pixel = max(SPREAD(at) * exp2(scene.detail), 1e-5);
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

// `on` is the place on the surface, and `own` a number of the thing.
Paint paint(int kind, vec3 given, vec2 on, float own, vec3 place, vec3 normal)
{
	vec3 color = given, glow = vec3(0.0);
	float shine = 0.0;
	if (kind == PAINT) {
		// Panels with gaps, which are a little darker or brighter.
		vec2 at = on / vec2(1.2, 0.8);
		at.x += 0.5 * mod(floor(at.y), 2.0);
		float gap = max(line(at.x, 0.008), line(at.y, 0.012));
		color *= (0.92 + 0.10 * random(floor(at + 0.5))) * (1.0 - 0.65 * gap);
		shine = 0.10;
	} else if (kind == METAL) {
		vec3 steel = LOOK(plate, on * 0.6).rgb;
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
		glow = display(on, own) * scene.sun.a;
		color = vec3(0.02);
		shine = 0.25;
	} else if (kind == CELLS) {
		vec2 at = on * 1.6;
		float gap = max(line(at.x, 0.04), line(at.y, 0.04));
		color = mix(vec3(0.02, 0.05, 0.16), vec3(0.50, 0.52, 0.56), gap);
		shine = mix(0.6, 0.1, gap);
	} else if (kind == FLOOR) {
		vec2 at = on / 0.9;
		float gap = max(line(at.x, 0.012), line(at.y, 0.012));
		color *= (0.95 + 0.07 * random(floor(at + 0.5))) * (1.0 - 0.7 * gap);
		shine = 0.55 * (1.0 - gap);
	} else if (kind == PLANET) {
		color = LOOK(planet, on).rgb;
		// The lava has light of its own, and the air a thin blue border.
		glow = color * smoothstep(0.45, 0.95, color.r - color.b) * 0.35;
		float rim = 1.0 - abs(dot(normal, normalize(scene.eye.xyz - place)));
		glow += vec3(0.20, 0.42, 0.95) * pow(rim, 5.0) * max(dot(normal, scene.light.xyz) + 0.15, 0.0) * 1.2;
	} else if (kind == ROBOT) {
		// Only the eyes are this blue.
		glow = given.b > 0.95 && given.r < 0.5 ? given * 0.8 : vec3(0.0);
		shine = 0.20;
	} else {
		// Stone with fine grain.
		float grain = random(floor(place.xz * 9.0) + floor(place.y * 9.0));
		color *= 0.85 + 0.3 * grain * exp2(-min(length(place - scene.eye.xyz) * 0.05, 9.0));
	}
	// Lamps are brighter than what they light.
	return Paint(color, shine, glow * (kind == LAMP ? 3.0 : 1.0));
}
