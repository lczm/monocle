// shifts, arithmetic right shift, and precedence
int main() {
  int x = 1 << 4;       // 16
  int y = x >> 2;       // 4
  int z = -32 >> 2;     // -8, arithmetic shift
  int w = 1 + 2 << 3;   // (1 + 2) << 3 = 24, shift is looser than +
  return (y << 4) + z + w; // 64 - 8 + 24 = 80
}
