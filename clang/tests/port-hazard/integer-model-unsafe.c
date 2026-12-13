// CHECKS: port-hazard-integer-model
struct on_disk {
  long offset; // NONCOMPLIANT
  unsigned long sizes[2]; // NONCOMPLIANT
};
int handle(void *p) { return (int)p; } // NONCOMPLIANT
long token(void *p) { return (long)p; } // NONCOMPLIANT
int narrow(long value) {
  int result = value; // NONCOMPLIANT
  unsigned count = (unsigned)value + 0;
  return result + (int)count + (value > 0 ? 1 : 0);
}
unsigned truncate(unsigned long size) { return size; } // NONCOMPLIANT
int big(void) { return 4294967296L; } // NONCOMPLIANT
unsigned char wrap(void) { return 300L; } // NONCOMPLIANT
unsigned negated(void) { return -1L; } // NONCOMPLIANT
