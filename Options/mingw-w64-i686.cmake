# CMake toolchain: cross-compile a 32-bit Windows exe with mingw-w64 (brew).
# Use in CLion: Settings > Build > CMake > profile > "CMake options":
#   -DCMAKE_TOOLCHAIN_FILE=${projectDir}/mingw-w64-i686.cmake
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR i686)

set(TRIPLE i686-w64-mingw32)
set(CMAKE_C_COMPILER   ${TRIPLE}-gcc)
set(CMAKE_CXX_COMPILER ${TRIPLE}-g++)
set(CMAKE_RC_COMPILER  ${TRIPLE}-windres)

# mingw sysroot (brew). Adjust if your mingw-w64 version differs.
set(_mgw /opt/homebrew/Cellar/mingw-w64/14.0.0_1/toolchain-i686/i686-w64-mingw32)
if(EXISTS "${_mgw}")
    set(CMAKE_FIND_ROOT_PATH "${_mgw}")
endif()
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
