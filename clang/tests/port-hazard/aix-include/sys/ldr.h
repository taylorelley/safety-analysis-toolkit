/* Stand-in for an AIX system header, for fixtures only. */
#pragma once
typedef int (*aix_entry_stub)(void);
aix_entry_stub load(char *path, unsigned int flags, char *libpath);
int unload(void *function);
