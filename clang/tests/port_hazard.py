# SPDX-License-Identifier: Apache-2.0
"""Known-answer fixtures for the port-hazard-* checks.

Each fixture in port-hazard/ starts with a ``CHECKS:`` comment naming the
checks it exercises and may add an ``ARGS:`` comment with compiler arguments
(default -std=c99). Arguments are resolved from the fixture directory, which
holds stand-in AIX headers under aix-include/. Every line marked NONCOMPLIANT
must receive a diagnostic from one of the named checks and no other line may.
``*-unsafe`` fixtures must have at least one such line and ``*-safe``
fixtures none. Every registered port-hazard check needs a safe and an unsafe
C fixture.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

exe, module, base = sys.argv[1:]
module, base = Path(module).resolve(), Path(base).resolve()
fixtures = Path(base) / "port-hazard"
diagnostic = re.compile(r"^(.*?):(\d+):\d+: (?:warning|error): .*\[([\w.,-]+)\]$")
listed = subprocess.run(
    [exe, f"--load={module}", "--checks=-*,port-hazard-*", "--list-checks"],
    capture_output=True, text=True, timeout=60, check=True).stdout
registered = set(re.findall(r"port-hazard-[\w-]+", listed))
failures = []
safe, unsafe = set(), set()
sources = sorted(p for p in fixtures.iterdir() if p.suffix in (".c", ".cpp"))
for source in sources:
    text = source.read_text()
    checks = re.search(r"CHECKS:\s*([\w.,*-]+)", text).group(1).split(",")
    args = re.search(r"ARGS:\s*(.*?)\s*(?:\*/)?$", text, re.M)
    args = args.group(1).split() if args else ["-std=c99"]
    expected = {n for n, line in enumerate(text.splitlines(), 1) if "NONCOMPLIANT" in line}
    result = subprocess.run(
        [exe, f"--load={module}", "--checks=-*," + ",".join(checks), str(source), "--", *args],
        capture_output=True, text=True, timeout=120, cwd=fixtures)
    actual = set()
    for line in (result.stdout + result.stderr).splitlines():
        match = diagnostic.match(line)
        if match and Path(match.group(1)).name == source.name and any(
                c in checks for c in match.group(3).split(",")):
            actual.add(int(match.group(2)))
    is_safe = source.stem.endswith("-safe")
    if expected != actual or (is_safe == bool(expected)):
        failures.append(f"{source.name}: missing {sorted(expected - actual)} unexpected {sorted(actual - expected)}\n"
                        + result.stdout + result.stderr)
    if result.returncode != 0:
        failures.append(f"{source.name}: clang-tidy exit {result.returncode}\n{result.stderr}")
    if source.suffix == ".c":
        (safe if is_safe else unsafe).update(checks)
    # All checks together must not crash and must export located diagnostics.
    with tempfile.TemporaryDirectory() as scratch:
        export = Path(scratch) / "fixes.yaml"
        together = subprocess.run(
            [exe, f"--load={module}", "--checks=-*,port-hazard-*", f"--export-fixes={export}",
             str(source), "--", *args],
            capture_output=True, text=True, timeout=300, cwd=fixtures)
        if together.returncode < 0 or "Stack dump" in together.stderr:
            failures.append(f"{source.name}: crash with all checks enabled\n{together.stderr[-2000:]}")
        if export.exists():
            if re.search(r"^\s+FilePath:\s+''\s*$", export.read_text(), re.M):
                failures.append(f"{source.name}: diagnostic exported without a source location")
        elif expected:
            failures.append(f"{source.name}: expected diagnostics but none were exported with all checks enabled")
for kind, covered in (("safe", safe), ("unsafe", unsafe)):
    missing = sorted(registered - covered)
    if missing:
        failures.append(f"checks without a {kind} C fixture: {missing}")
if failures:
    print("\n\n".join(failures))
    sys.exit(1)
print(f"{len(registered)} port-hazard checks passed {len(sources)} known-answer fixtures")
