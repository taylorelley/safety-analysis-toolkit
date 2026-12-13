# AIX to Linux port-hazard checks

The `port-hazard-*` checks report C and C++ code whose meaning can change when
code built on AIX (POWER, big-endian, XL C/C++) is rebuilt for Linux on x86_64
or AArch64 (little-endian, GCC or Clang). They find these hazards statically,
before differential tests against the AIX binary hit them. They are original
checks in the `SafetyMisra` Clang-Tidy module, claim no MISRA guideline, and
report into their own `port-hazard` finding category so they can feed the port
plan and the differential-runner normaliser review separately from MISRA
findings.

`safety scan` enables them whenever `tools.clang_module` is configured. Run them
on the code as it is built for the Linux target: diagnostics such as truncation
depend on the target's type sizes. A finding is a place to review, not a
defect: code that never crosses platforms (no shared files, wire formats or
memory overlays) can be correct on both.

| Check | Reports | Cannot find |
| --- | --- | --- |
| `port-hazard-type-punning` | Unions whose members have different scalar or element sizes, or different scalar classes (integer, floating-point or pointer, for example `uint32_t` overlaid with `float`); explicit casts between pointers to scalars of different sizes or classes | Punning through `memcpy`, `void *` round trips, integer arithmetic on addresses, or same-class reinterpretation (for example `uint32_t` as `int32_t`) |
| `port-hazard-raw-record-io` | A record or multibyte scalar passed as the buffer of `fwrite`, `fread`, `write`, `read`, `pwrite`, `pread`, `send`, `recv`, `sendto` or `recvfrom` | Wrappers around these calls, `mmap`, shared memory, `msgsnd`/`msgrcv`, serialisation through `memcpy` into a byte buffer first |
| `port-hazard-bit-field` | Every bit-field declaration | Whether the record is ever serialised, overlaid or shared; bit-fields used only in memory are portable |
| `port-hazard-char-signedness` | A plain `char` value widened to a larger integer (comparison, arithmetic, initialisation, call argument, including inside `ctype.h` macros) and plain `char` array subscripts | Equality with constants 0 to 127 and `switch` conditions are not reported; values that are known to be in 0 to 127 at run time still are |
| `port-hazard-long-double` | Declarations, typedefs (including function-pointer types whose return or parameter types are `long double`), literals and casts of `long double` (and `_Complex long double`) | Library functions such as `strtold` and `printf("%Lf")` used without a `long double` object in the source |
| `port-hazard-packing` | `#pragma pack`, `#pragma align`, `#pragma options align=`, the `packed` attribute and GNU or XL `aligned` attributes | `_Pragma` operators and pragmas produced by macros; `alignas`/`_Alignas` (standard) is not reported |
| `port-hazard-aix-api` | AIX-only headers (`odmi.h`, `sys/cfgodm.h`, `sys/srcobj.h`, `spc.h`, `sys/errids.h`, `sys/systemcfg.h`, `sys/ldr.h`, `sys/vminfo.h`, `procinfo.h`, `libperfstat.h`, `sys/procfs.h`); calls to ODM (`odm_*`), SRC, errlog, the run-time loader (`load`, `loadquery`, `loadbind`, `unload`), `getprocs`, `getthrds`, `perfstat_*`, `sysconfig` and similar; `_system_configuration`; AIX-only signals such as `SIGDANGER` | Interfaces outside the list, calls through function pointers, AIX behaviour differences in shared interfaces (for example `signal()` semantics, `errno` values, `ioctl` codes), and functions the project defines itself with AIX names |
| `port-hazard-platform-conditional` | `#ifdef`, `#ifndef`, `#elifdef`, `#elifndef`, `defined()` and expansions of `_AIX*`, `__xlC__`, `__xlc__`, `__IBMC__`, `__IBMCPP__`, `__TOS_AIX__`, `__64BIT__`, `__ibmxl__` and `__open_xl__` | `#if _AIX` when the macro is undefined (no expansion occurs), and build-system conditionals |
| `port-hazard-integer-model` | Pointers cast to integers narrower than a pointer or to `long`; implicit narrowing of `long` values whose value does not survive conversion to the destination type (constant values that fit, such as `10L` assigned to an `int`, are not reported); record fields declared directly as `long` or `unsigned long` | Explicit narrowing casts (other than pointer to integer), `long` hidden behind project typedefs, and on-disk formats built from `int` assumptions |

The AIX interface list and the signal list are the implementation author's
reading of AIX documentation and need review against the AIX release the code
targets [verify]. The `load`, `unload`, `src*` and `sysconfig` names are
reported only when declared by a system header, because projects often use
these names themselves; other names are reported whenever the function is not
defined in the translation unit.

## Known-answer fixtures

`clang/tests/port-hazard/` holds a safe and an unsafe C fixture for every
check, plus C++ fixtures covering templates and C++ casts. CTest
`port-hazard` (`clang/tests/port_hazard.py`) requires every line marked
`NONCOMPLIANT` in an unsafe fixture to receive a diagnostic, no other line to
receive one, and every safe fixture to receive none. It also runs every check
together over every fixture to detect crashes and unlocated diagnostics.
`aix-include/` holds minimal original stand-ins for AIX system headers so the
fixtures compile on Linux; they are not copies of AIX headers.

## Building against AIX headers

A project built for Linux with an AIX compatibility layer (for example an
aixkit tree that provides AIX headers) is scanned like any other: put the
layer's include directories in the compilation database as `-isystem` paths so
that AIX declarations count as system declarations. The checks have been
exercised with the stand-in headers only; a scan of a real aixkit-built
project has not yet been run [verify before relying on it].

## Guideline tags and Rust carry-across

Port-hazard findings carry CWE and CERT C tags from the bundled guideline
registries, and `guideline-carry.json` records how each finding carries across
to Rust (see [guideline registries](guidelines.md)).
