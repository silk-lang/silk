enum Scale {
  SCALE_FACTOR = 7,
  SCALE_OFFSET = 1,
};

static inline int scale_it(int x) {
  return x * SCALE_FACTOR + SCALE_OFFSET;
}

int compute(int x) {
  return scale_it(x) + 6;
}

int main(void) {
  return compute(5);
}
