int main() {
  long n = 30;
  // shift result type promotes LHS (1 is an int)
  // (1 << n) * 4 is 4294967296
  // if its typed as an int, then it will be == 0 (the correct case)
  // if its typed as a long, it can represent 4294967296 and is wrong
  return ((1 << n) * 4) == 0; // 1
}
