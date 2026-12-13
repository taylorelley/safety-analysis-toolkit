// CHECKS: port-hazard-type-punning
#include <stdint.h>
#include <stdlib.h>
union same_integer_class {
  uint32_t word;
  int32_t signed_word;
};
union bytes_only {
  char text[8];
  unsigned char raw[8];
};
struct not_a_union {
  uint32_t word;
  unsigned char bytes[4];
};
uint32_t from_buffer(const unsigned char *buffer) {
  /* Explicit big-endian assembly is independent of host byte order. */
  return (uint32_t)buffer[0] << 24 | (uint32_t)buffer[1] << 16 | (uint32_t)buffer[2] << 8 | buffer[3];
}
int32_t *same_width(uint32_t *value) { return (int32_t *)value; }
uint32_t *allocate(void) { return (uint32_t *)malloc(sizeof(uint32_t)); }
void *erase(uint32_t *value) { return (void *)value; }
