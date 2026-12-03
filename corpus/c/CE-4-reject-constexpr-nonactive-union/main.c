union U { int i; float f; };
constexpr union U u = { .i = 1 };
constexpr float bad = u.f;
