// bitwise operators used as masks and flags
int set_bit(int value, int mask) { return value | mask; }

int clear_bit(int value, int mask) { return value & ~mask; }

int toggle_bit(int value, int mask) { return value ^ mask; }

int main() {
  int flags = 0;
  flags = set_bit(flags, 1);   // 1
  flags = set_bit(flags, 4);   // 5
  flags = set_bit(flags, 8);   // 13
  flags = clear_bit(flags, 4); // 9
  flags = toggle_bit(flags, 2); // 11
  return flags & 15;
}
