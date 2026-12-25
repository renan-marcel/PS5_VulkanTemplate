// A sheet of points, row by row. The first point of each row is tied.
layout (local_size_x = 8, local_size_y = 8) in;

struct Shown {
	vec4 place;
	vec4 normal;
};

layout (set = 0, binding = 0) buffer Now { vec4 now[]; };
layout (set = 0, binding = 1) buffer Next { vec4 next[]; };
layout (set = 0, binding = 2) buffer Before { vec4 before[]; };
layout (set = 0, binding = 3) buffer Vertices { Shown shown[]; };
layout (set = 0, binding = 4) buffer Touched { uint touched; };

layout (push_constant) uniform Step {
	vec4 ball;    // Middle and radius.
	vec4 wind;    // Meters per second, and the time.
	vec2 cell;    // Distance between points at rest.
	float seconds; // In this step.
	uint side;    // Points in a row, and rows.
	uint last;    // Count the points that touch the ball.
} step_;

bool inside(ivec2 at)
{
	return all(greaterThanEqual(at, ivec2(0))) && all(lessThan(at, ivec2(step_.side)));
}

uint number(ivec2 at)
{
	return uint(at.y) * step_.side + uint(at.x);
}
