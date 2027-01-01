int as_int(int x) { return x; }

int main() {
  // x is a long: 0x00000000ffffffff.
  long x = 4294967295;
  // converting to an int will only read the first 4 bytes
  // which is -1 when loaded with lw (2s complement)
  int i = as_int(x);
  return i == -1;
}
