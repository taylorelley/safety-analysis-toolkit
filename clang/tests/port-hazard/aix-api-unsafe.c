// CHECKS: port-hazard-aix-api
// ARGS: -std=c99 -isystem aix-include
#include <odmi.h> // NONCOMPLIANT
#include <sys/systemcfg.h> // NONCOMPLIANT
#include <sys/ldr.h> // NONCOMPLIANT
#include <aix_signal.h>
#include <signal.h>
int start(void) {
  if (odm_initialize() < 0) return -1; // NONCOMPLIANT
  int cpu = _system_configuration.implementation; // NONCOMPLIANT
  aix_entry_stub entry = load("libx.a", 0, 0); // NONCOMPLIANT
  signal(SIGDANGER, SIG_IGN); // NONCOMPLIANT
  return cpu + (entry != 0) + odm_terminate(); // NONCOMPLIANT
}
#ifdef SIGWAITING // NONCOMPLIANT
int waiting = 1;
#endif
