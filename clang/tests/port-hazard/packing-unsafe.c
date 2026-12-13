// CHECKS: port-hazard-packing
#pragma pack(push, 1) // NONCOMPLIANT
struct wire {
  char tag;
  int value;
};
#pragma pack(pop) // NONCOMPLIANT
#pragma options align=packed // NONCOMPLIANT
#pragma options align=reset // NONCOMPLIANT
#pragma align(natural) // NONCOMPLIANT
struct __attribute__((packed)) record { // NONCOMPLIANT
  char tag;
  int value;
};
struct aligned {
  int value __attribute__((aligned(16))); // NONCOMPLIANT
};
/* NONCOMPLIANT */ #pragma \
pack(push, 1)
#pragma pack/* NONCOMPLIANT */\
(push, 1)
/* NONCOMPLIANT */ #pragma \
pack(pop)
