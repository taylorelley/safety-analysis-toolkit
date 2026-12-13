/* Stand-in for an AIX system header, for fixtures only. */
#pragma once
struct aix_system_configuration_stub { int architecture; int implementation; };
extern struct aix_system_configuration_stub _system_configuration;
