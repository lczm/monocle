int main() {
  int x = 1;
  int *p = &x;
  int **pp = &p;
  **pp = 3;
  return x;
}
