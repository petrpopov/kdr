// win32/debug_log.hpp — lightweight trace log, active only when OPT_SELFTEST is set.
#pragma once

namespace options::win32 {

/// @brief True if OPT_SELFTEST is present in the environment (cached).
bool selftestEnabled();
/// @brief Append a line to options_debug.log (no-op unless selftest is enabled).
void traceLog(const char* msg);
/// @brief printf-style trace for a single int argument.
void traceLogf(const char* fmt, int arg);

}  // namespace options::win32
