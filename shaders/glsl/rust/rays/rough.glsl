// Only the shiniest surfaces are smooth.
float rough_of(float shine)
{
	return shine > 0.9 ? 0.0 : (1.0 - shine) * 0.1;
}
