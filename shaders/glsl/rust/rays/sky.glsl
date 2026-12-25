// The light of an open day. Y points up.
const vec3 SUN = normalize(vec3(0.45, 0.75, 0.5));

vec3 sky(vec3 way)
{
	vec3 high = mix(vec3(0.62, 0.71, 0.80), vec3(0.16, 0.30, 0.55), sqrt(max(way.y, 0.0)));
	vec3 low = vec3(0.50, 0.55, 0.60);
	vec3 color = mix(low, high, smoothstep(-0.08, 0.02, way.y));
	return color + vec3(1.0, 0.85, 0.6) * pow(max(dot(way, SUN), 0.0), 400.0);
}

// From everywhere but the sun.
vec3 around(vec3 normal)
{
	return mix(vec3(0.22, 0.20, 0.19), vec3(0.40, 0.46, 0.56), normal.y * 0.5 + 0.5);
}

vec3 sun(vec3 normal)
{
	return vec3(0.85, 0.77, 0.64) * max(dot(normal, SUN), 0.0);
}
