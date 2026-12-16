int fib(int n) {
  if (n <= 1) {
    return n;
  }
  return fib(n - 1) + fib(n - 2);
}

int main() {
  // recursive fibonacci to test functions
  return fib(10);
}
