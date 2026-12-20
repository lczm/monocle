int twice(int x) { return x * 2; }

int main() {
  float f = 2.9f;
  // f will truncate towards 2
  // and 1.9 will truncate to 1
  // so this will be (2 * 2) + (1 * 2) = 6
  return twice(f) + twice(1.9f);
}
