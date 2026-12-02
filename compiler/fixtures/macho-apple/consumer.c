extern int silk_answer(int);
extern const int silk_data;

int main(void) {
  return silk_data != 40 || silk_answer(silk_data) != 42;
}
