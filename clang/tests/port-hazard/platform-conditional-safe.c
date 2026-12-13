// CHECKS: port-hazard-platform-conditional
#ifdef __linux__
int platform = 1;
#endif
#if defined(__LP64__)
int wide = 1;
#endif
#ifndef PROJECT_OPTION
int option = 0;
#endif
