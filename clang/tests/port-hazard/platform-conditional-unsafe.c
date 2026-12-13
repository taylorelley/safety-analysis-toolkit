// CHECKS: port-hazard-platform-conditional
#ifdef _AIX // NONCOMPLIANT
int platform = 1;
#endif
#if defined(__xlC__) || defined(__IBMC__) // NONCOMPLIANT
int compiler = 1;
#endif
#ifndef __64BIT__ // NONCOMPLIANT
int narrow = 1;
#endif
