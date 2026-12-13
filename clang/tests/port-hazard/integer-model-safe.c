// CHECKS: port-hazard-integer-model
#include <stddef.h>
#include <stdint.h>
struct on_disk {
  int64_t offset;
  uint32_t sizes[2];
  size_t in_memory_only;
};
uintptr_t handle(void *p) { return (uintptr_t)p; }
intptr_t token(void *p) { return (intptr_t)p; }
long widen(int value) { long result = value; return result + 1L; }
int constant(void) { int x = 10L; return x; }
int truth(void *p) { return p ? 1 : 0; }
int negative(void) { return -1L; }
unsigned char small_unsigned(void) { return 200L; }
