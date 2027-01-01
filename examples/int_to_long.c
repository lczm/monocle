long as_long(long x) { return x; }

int main() {
  // x is an int, will be loaded with lw
  // then sign extends to 8 bytes
  int x = -1;
  // reading it as a long will keep the same value
  long y = as_long(x);
  return y == -1;
}
