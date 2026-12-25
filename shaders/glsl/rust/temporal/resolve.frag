#version 450
#extension GL_GOOGLE_include_directive : require
#include "../motion/history.glsl"

// Adds one small frame to a large picture that many frames made.

layout (set = 0, binding = 0) uniform sampler2D colors;
layout (set = 0, binding = 1) uniform sampler2D motions;
layout (set = 0, binding = 2) uniform sampler2D ways;    // How far everything was.
layout (set = 0, binding = 3) uniform sampler2D depths;
layout (set = 0, binding = 4) uniform sampler2D last_depths;
// The last large picture, and in alpha how many samples each pixel has.
layout (set = 0, binding = 5) uniform sampler2D last;

layout (push_constant) uniform Settings {
	vec4 lens;
	vec2 own;     // The shift of this frame, in its pixels.
	vec2 shift;   // How much more the last frame was moved.
	uint valid;   // There is a last frame.
} settings;

layout (location = 0) in vec2 inAt;

layout (location = 0) out vec4 outColor;

// Brightness, and two differences of colors. Limits fit tighter around these.
vec3 split(vec3 c)
{
	return vec3(dot(c, vec3(0.25, 0.5, 0.25)), 0.5 * (c.r - c.b), dot(c, vec3(-0.25, 0.5, -0.25)));
}

vec3 joined(vec3 c)
{
	return vec3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

// Catmull and Rom's curve through 4x4 pixels, in nine reads.
vec3 smooth_last(vec2 at)
{
	vec2 size = vec2(textureSize(last, 0));
	vec2 p = at * size - 0.5, base = floor(p), f = p - base;
	vec2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
	vec2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
	vec2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
	vec2 w3 = f * f * (-0.5 + 0.5 * f);
	vec2 w12 = w1 + w2;
	vec2 a = (base - 0.5) / size, b = (base + 0.5 + w2 / w12) / size, c = (base + 2.5) / size;
	vec3 sum = textureLod(last, vec2(a.x, a.y), 0.0).rgb * w0.x * w0.y
		+ textureLod(last, vec2(b.x, a.y), 0.0).rgb * w12.x * w0.y
		+ textureLod(last, vec2(c.x, a.y), 0.0).rgb * w3.x * w0.y
		+ textureLod(last, vec2(a.x, b.y), 0.0).rgb * w0.x * w12.y
		+ textureLod(last, vec2(b.x, b.y), 0.0).rgb * w12.x * w12.y
		+ textureLod(last, vec2(c.x, b.y), 0.0).rgb * w3.x * w12.y
		+ textureLod(last, vec2(a.x, c.y), 0.0).rgb * w0.x * w3.y
		+ textureLod(last, vec2(b.x, c.y), 0.0).rgb * w12.x * w3.y
		+ textureLod(last, vec2(c.x, c.y), 0.0).rgb * w3.x * w3.y;
	return max(sum, 0.0);
}

void main()
{
	ivec2 most = textureSize(colors, 0) - 1;
	vec2 size = vec2(most + 1), ratio = vec2(textureSize(last, 0)) / size;
	vec2 p = inAt * size + settings.own;
	ivec2 middle = ivec2(floor(p));

	// Only samples close to the large pixel add to it. All nine tell which colors
	// are possible, and the one in front where the edge goes.
	vec4 close = vec4(0.0);
	vec3 low = vec3(1e6), high = vec3(-1e6), sum = vec3(0.0), squares = vec3(0.0);
	ivec2 front = clamp(middle, ivec2(0), most);
	float depth = 2.0;
	for (int i = 0; i < 9; i++) {
		ivec2 pixel = clamp(middle + ivec2(i % 3, i / 3) - 1, ivec2(0), most);
		vec3 color = split(texelFetch(colors, pixel, 0).rgb);
		vec2 away = (vec2(pixel) + 0.5 - p) * ratio;
		close += vec4(color, 1.0) * exp(-2.29 * dot(away, away));
		low = min(low, color);
		high = max(high, color);
		sum += color;
		squares += color * color;
		float here = texelFetch(depths, pixel, 0).r;
		if (here < depth) {
			depth = here;
			front = pixel;
		}
	}

	vec2 motion = texelFetch(motions, front, 0).xy;
	vec2 before = (vec2(front) + 0.5) / size + motion;
	vec2 at = inAt + motion;
	if (settings.valid == 0 || at != clamp(at, vec2(0.0), vec2(1.0))
			|| !known(last_depths, before, texelFetch(ways, front, 0).r, settings.shift, settings.lens)) {
		// Smooth, and soon replaced.
		outColor = vec4(textureLod(colors, p / size, 0.0).rgb, 0.1);
		return;
	}

	vec3 old = split(smooth_last(at));
	vec3 mean = sum / 9.0;
	vec3 spread = sqrt(max(squares / 9.0 - mean * mean, 0.0));
	// What stands still can have details that none of these samples hit.
	float speed = clamp(length(motion * vec2(textureSize(last, 0))) / 8.0, 0.0, 1.0);
	float wide = mix(2.0, 1.0, speed);
	low = max(low - 0.5 * (wide - 1.0) * spread, mean - 1.25 * wide * spread);
	high = min(high + 0.5 * (wide - 1.0) * spread, mean + 1.25 * wide * spread);
	vec3 kept = clamp(old, low, high);
	// A frame adds this much to a pixel on average. Pictures of too many frames
	// would add up tiny errors of the ways, and lag behind.
	float each = 1.37 / (ratio.x * ratio.y);
	float limit = each * mix(16.0, 6.0, speed);
	float count = min(textureLod(last, at, 0.0).a, limit);
	// A color that was impossible says little about this place.
	count *= 1.0 / (1.0 + 8.0 * abs(kept.x - old.x));
	// Few samples would leave holes between them.
	vec3 smoothed = split(textureLod(colors, p / size, 0.0).rgb);
	close += vec4(smoothed, 1.0) * each * clamp(1.0 - count / (6.0 * each), 0.0, 1.0);
	vec3 color = (kept * count + close.rgb) / (count + close.a);
	outColor = vec4(joined(color), count + close.a);
}
