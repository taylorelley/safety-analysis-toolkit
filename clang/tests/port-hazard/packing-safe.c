// CHECKS: port-hazard-packing
// ARGS: -std=c11
#pragma once
#pragma GCC diagnostic push
#pragma GCC diagnostic pop
struct record {
  char tag;
  int value;
};
struct aligned {
  _Alignas(16) int value;
};
