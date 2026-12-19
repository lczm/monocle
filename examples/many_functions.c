int add(int a, int b) { return a + b; }

int sub(int a, int b) { return a - b; }

int mul(int a, int b) { return a * b; }

int main() {
  // add(6, 6) = 12
  return add(mul(2, 3), sub(10, 4));
}
