// will reject but it should not, it should just create a new scope
int main() {
  int i = 5;
  for (int i = 0; i < 1; i = i + 1) {
  }
  return i;
}
