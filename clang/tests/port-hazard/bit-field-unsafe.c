// CHECKS: port-hazard-bit-field
struct flags {
  unsigned ready : 1; // NONCOMPLIANT
  unsigned mode : 3; // NONCOMPLIANT
  unsigned : 4; // NONCOMPLIANT
};
