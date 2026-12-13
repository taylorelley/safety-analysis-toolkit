// CHECKS: port-hazard-aix-api
// ARGS: -std=c99
#include <signal.h>
#include <unistd.h>
/* Project functions that share AIX names are not AIX interfaces. */
static int load(const char *path) { return path != 0; }
int odm_initialize(void) { return 0; }
int start(void) {
  signal(SIGTERM, SIG_IGN);
  return load("config") + odm_initialize() + (int)sysconf(_SC_NPROCESSORS_ONLN);
}
