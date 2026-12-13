// CHECKS: port-hazard-raw-record-io
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>
void save(FILE *f, uint32_t value) {
  unsigned char bytes[4] = {(unsigned char)(value >> 24), (unsigned char)(value >> 16),
                            (unsigned char)(value >> 8), (unsigned char)value};
  fwrite(bytes, 1, sizeof bytes, f);
}
void copy(int in, int out, char *buffer, size_t size) {
  ssize_t n = read(in, buffer, size);
  if (n > 0) write(out, buffer, (size_t)n);
}
void text(FILE *f, const char *line) { fwrite(line, 1, 4, f); }
