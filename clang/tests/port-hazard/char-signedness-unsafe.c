// CHECKS: port-hazard-char-signedness
// ARGS: -std=c99 -fsigned-char
#include <ctype.h>
int classify(char c, const int *table) {
  if (c < 0) return -1; // NONCOMPLIANT
  if (c == 0xE9) return 1; // NONCOMPLIANT
  int widened = c; // NONCOMPLIANT
  int sum = widened + table[c]; // NONCOMPLIANT
  return sum + isalpha(c) + (isdigit)(c); // NONCOMPLIANT
}
long scale(char c) { return (long)c * 3; } // NONCOMPLIANT
int classify128(char c) {
  if (c == (((__int128)1) << 100)) return 2; // NONCOMPLIANT
  if (c == (__int128)200) return 3; // NONCOMPLIANT
  return 0;
}
