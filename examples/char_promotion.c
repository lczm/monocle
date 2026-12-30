int main() {
  char c = 200;
  char z = 0;
  int neg = (-c) == -200; // char promotes to int before -
  int not = (~z) == -1;   // char promotes to int before ~
  // returns 11
  return neg * 10 + not ;
}