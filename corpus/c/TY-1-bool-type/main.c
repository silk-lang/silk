bool b1 = true;
bool b2 = false;
static_assert(sizeof(bool) == 1 && (bool)42 == 1 && (bool)0 == 0);
