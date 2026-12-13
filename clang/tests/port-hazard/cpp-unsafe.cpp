// CHECKS: port-hazard-type-punning,port-hazard-char-signedness,port-hazard-long-double,port-hazard-integer-model
// ARGS: -std=c++17 -fsigned-char
#include <cstdint>
union Word { // NONCOMPLIANT
  std::uint32_t value;
  unsigned char bytes[4];
};
template <typename T> T twice(T value) { return value * 2; }
long double extended = twice(1.0L); // NONCOMPLIANT
std::uint8_t first(std::uint32_t &value) { return *reinterpret_cast<std::uint8_t *>(&value); } // NONCOMPLIANT
int code(char c) { return c + 1; } // NONCOMPLIANT
int handle(void *p) { return static_cast<int>(reinterpret_cast<std::intptr_t>(p)); }
long pointer_as_long(void *p) { return reinterpret_cast<long>(p); } // NONCOMPLIANT
