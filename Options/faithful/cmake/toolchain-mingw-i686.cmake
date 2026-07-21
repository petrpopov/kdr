# Cross-compile a 32-bit Windows exe with mingw-w64. Sysroot auto-discovered
# (no hardcoded brew version). Requires: brew install mingw-w64.
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR i686)

set(TRIPLE i686-w64-mingw32)
set(CMAKE_C_COMPILER   ${TRIPLE}-gcc)
set(CMAKE_CXX_COMPILER ${TRIPLE}-g++)
set(CMAKE_RC_COMPILER  ${TRIPLE}-windres)

# Discover the mingw sysroot: try the compiler, then the brew layout.
execute_process(COMMAND ${CMAKE_CXX_COMPILER} -print-sysroot
    OUTPUT_VARIABLE _mgw OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
if(NOT _mgw OR NOT EXISTS "${_mgw}")
    execute_process(COMMAND brew --prefix mingw-w64
        OUTPUT_VARIABLE _brew OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    if(_brew)
        file(GLOB _cand "${_brew}/toolchain-i686/${TRIPLE}")
        if(_cand)
            list(GET _cand 0 _mgw)
        endif()
    endif()
endif()
if(_mgw AND EXISTS "${_mgw}")
    set(CMAKE_FIND_ROOT_PATH "${_mgw}")
endif()

set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
