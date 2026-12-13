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
