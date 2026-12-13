// CHECKS: port-hazard-type-punning
#include <stdint.h>
union word_bytes { // NONCOMPLIANT
  uint32_t word;
  unsigned char bytes[4];
};
union wide_narrow { // NONCOMPLIANT
  uint64_t wide;
  uint16_t halves[4];
};
union int_double { // NONCOMPLIANT
  int i;
  double d;
};
unsigned char first_byte(uint32_t *value) {
  return *(unsigned char *)value; // NONCOMPLIANT
}
uint32_t from_buffer(const unsigned char *buffer) {
  return *(const uint32_t *)buffer; // NONCOMPLIANT
}
uint16_t low_half(uint32_t *value) { return *(uint16_t *)value; } // NONCOMPLIANT
union int_float { // NONCOMPLIANT
  uint32_t word;
  float real;
};
union double_words { // NONCOMPLIANT
  double real;
  uint64_t words;
};
float *as_float(uint32_t *value) { return (float *)value; } // NONCOMPLIANT
uint64_t *as_words(double *value) { return (uint64_t *)value; } // NONCOMPLIANT
