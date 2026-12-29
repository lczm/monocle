int main() {
  char c = 300;        // truncates to 44 (unsigned)
  int i = c;           // char read as int: 44
  long l = 4294967295; // low 32 bits are -1 as int
  int t = l;           // long -> int truncation: -1
  return i / 10 + t;   // 4 - 1 = 3
}
