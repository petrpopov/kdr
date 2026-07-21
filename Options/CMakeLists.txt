cmake_minimum_required(VERSION 3.16)
project(Options CXX)
enable_language(RC)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Cyrillic wide-string literals in the sources are UTF-8.
add_compile_options($<$<COMPILE_LANGUAGE:CXX>:-finput-charset=UTF-8>)
# .rc is UTF-8 (code_page 65001).
set(CMAKE_RC_FLAGS "${CMAKE_RC_FLAGS} --codepage=65001")

add_executable(Options WIN32
    src/main.cpp
    src/config.cpp
    src/video_enum.cpp
    src/modscan.cpp
    src/Options.rc
)
target_include_directories(Options PRIVATE src)

target_link_libraries(Options PRIVATE
    comctl32 shell32 gdi32 user32 ole32)

# Self-contained (no libgcc/libstdc++ runtime DLLs).
target_link_options(Options PRIVATE -static -static-libgcc -static-libstdc++)

# Keep debug builds debuggable (gdb/winedbg).
set(CMAKE_CXX_FLAGS_DEBUG "-g -O0")
