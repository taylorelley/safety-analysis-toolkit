// CHECKS: port-hazard-bit-field
#include <stdint.h>
#define READY 0x01u
#define MODE_MASK 0x0Eu
struct flags {
  uint8_t bits; /* explicit masks instead of bit-fields */
};
static inline unsigned mode(const struct flags *f) { return (f->bits & MODE_MASK) >> 1; }
