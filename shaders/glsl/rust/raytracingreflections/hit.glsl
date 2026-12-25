struct Hit {
	vec3 color;
	float far;
	vec3 normal;
	float shine;
};
layout (location = 0) rayPayloadInEXT Hit found;
