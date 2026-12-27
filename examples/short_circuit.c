int main() {
  int x = 0;
  int a = (5 && 7);       // 1, normalization
  int b = (0 || 42);      // 1, normalization
  int c = (0 && (x = 1)); // 0, rhs skipped: x stays 0
  int d = (1 || (x = 1)); // 1, rhs skipped: x stays 0
  int e = (0 || (x = 1)); // 1, rhs ran: x becomes 1
  if (a != 1)
    return 10;
  if (b != 1)
    return 11;
  if (c != 0)
    return 12;
  if (x != 1)
    return 13;
  return a + b + c + d + e; // 1+1+0+1+1 = 4
}
