#version 450

layout (set = 0, binding = 0) uniform Scene {
	mat4 projection;
	mat4 view;
} scene;

layout (location = 0) in vec3 inPosition;
layout (location = 1) in vec3 inNormal;
layout (location = 2) in vec2 inPlace;
layout (location = 3) in vec3 inColor;

layout (location = 0) out vec3 outNormal;
layout (location = 1) out vec2 outPlace;
layout (location = 2) out vec3 outColor;
layout (location = 3) out vec3 outSeen;

void main()
{
	// The view only turns and moves, so it keeps directions square.
	outNormal = mat3(scene.view) * inNormal;
	outSeen = vec3(scene.view * vec4(inPosition, 1.0));
	outPlace = inPlace;
	outColor = inColor;
	gl_Position = scene.projection * vec4(outSeen, 1.0);
}
