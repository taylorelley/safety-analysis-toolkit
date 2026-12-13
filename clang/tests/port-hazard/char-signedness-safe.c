// CHECKS: port-hazard-char-signedness
// ARGS: -std=c99 -fsigned-char
#include <ctype.h>
int classify(char c, unsigned char u, signed char s, const int *table) {
  if (c == 'a' || c != '\n') return 1;
  if (c == 0) return 2;
  if (c == (__int128)65) return 4;
  switch (c) {
  case 'x':
    return 3;
  default:
    break;
  }
  int widened = (unsigned char)c;
  int from_unsigned = u;
  int from_signed = s;
  char copy = c;
  return widened + from_unsigned + from_signed + table[(unsigned char)copy] + isalpha((unsigned char)c);
}
