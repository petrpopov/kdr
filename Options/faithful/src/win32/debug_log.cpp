// win32/debug_log.cpp — lightweight trace log, active only when OPT_SELFTEST is set.
#include "win32/debug_log.hpp"

#include <windows.h>
#include <cstdio>

namespace options::win32 {

bool selftestEnabled() {
    static int on = -1;
    if (on < 0)
        on = GetEnvironmentVariableW(L"OPT_SELFTEST", nullptr, 0) > 0 ? 1 : 0;
    return on != 0;
}

void traceLog(const char* m) {
    if (!selftestEnabled())
        return;
    if (FILE* f = fopen("options_debug.log", "a")) {
        fputs(m, f);
        fputc('\n', f);
        fclose(f);
    }
}
void traceLogf(const char* fmt, int a) {
    char b[128];
    _snprintf(b, sizeof(b), fmt, a);
    traceLog(b);
}

} // namespace options::win32
