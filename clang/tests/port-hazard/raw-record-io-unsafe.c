// CHECKS: port-hazard-raw-record-io
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>
struct header {
  uint32_t magic;
  long length;
};
void save(FILE *f, const struct header *h, uint32_t count) {
  fwrite(h, sizeof *h, 1, f); // NONCOMPLIANT
  fwrite(&count, sizeof count, 1, f); // NONCOMPLIANT
}
void load(int fd, struct header *h, struct header table[4]) {
  read(fd, h, sizeof *h); // NONCOMPLIANT
  read(fd, table, 4 * sizeof table[0]); // NONCOMPLIANT
  read(fd, (char *)h, sizeof *h); // NONCOMPLIANT
}
