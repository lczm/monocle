int main() {
  char c = 300;             // truncates to 44 (unsigned)
  int i = c;                // char read as int: 44
  long l = 4294967295;      // low 32 bits are -1 as int
  int t = l;                // long -> int truncation: -1
  int big = 4294967295 > 0; // literal is long: 1
  char d;
  int w = (d = 300) / 10; // assignment value converted to char: 44 / 10 = 4
  return i / 10 + t + big + w; // 4 - 1 + 1 + 4 = 8
}
