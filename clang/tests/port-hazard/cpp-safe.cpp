// CHECKS: port-hazard-type-punning,port-hazard-char-signedness,port-hazard-long-double,port-hazard-integer-model
// ARGS: -std=c++17 -fsigned-char
#include <cstdint>
#include <cstring>
template <typename T> T twice(T value) { return value * 2; }
double plain = twice(1.0);
std::uint32_t load_be(const unsigned char *b) {
  return std::uint32_t{b[0]} << 24 | std::uint32_t{b[1]} << 16 | std::uint32_t{b[2]} << 8 | b[3];
}
int code(char c) { return static_cast<unsigned char>(c) + 1; }
std::uintptr_t handle(void *p) { return reinterpret_cast<std::uintptr_t>(p); }
