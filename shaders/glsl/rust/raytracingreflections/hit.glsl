struct Hit {
	vec3 color;
	float far;
	vec3 normal;
	float shine;
};
#ifndef HIT_ONLY
layout (location = 0) rayPayloadInEXT Hit found;
#endif
