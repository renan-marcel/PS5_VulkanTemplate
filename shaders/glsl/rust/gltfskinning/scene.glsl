// What every stage reads. Lengths are meters, and Y points up.
#define JOINTS 64

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
	mat4 map;               // From the world to the shadow map.
	vec4 light;
	vec4 eye;
	vec4 background;
	float texel;            // Size of one pixel of the shadow map in the world.
	float walked;           // How far the robot went.
	mat4 joints[JOINTS];    // From where each joint rests to where it is.
	vec4 bones[JOINTS * 2]; // Both ends of each bone.
} scene;

// Mix the joints of a vertex. The sum of the weights is one.
mat4 skin(uvec4 joints, vec4 weights)
{
	return scene.joints[joints.x] * weights.x + scene.joints[joints.y] * weights.y
		+ scene.joints[joints.z] * weights.z + scene.joints[joints.w] * weights.w;
}
