int main() {
  int x = 10;
  int y = 20;
  int *x_ptr = &x;
  y = *x_ptr;
  return y;
}