// SPDX-License-Identifier: Apache-2.0
// Original AIX-to-Linux port-hazard checks (port-hazard-*).
#pragma once
#include "clang-tidy/ClangTidyModule.h"

namespace safety::port {
void addChecks(clang::tidy::ClangTidyCheckFactories &Factories);
}
