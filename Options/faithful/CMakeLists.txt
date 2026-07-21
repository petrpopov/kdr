cmake_minimum_required(VERSION 3.21)
project(options_faithful CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(OPTIONS_BUILD_APP   "Build the Windows Options.exe (requires mingw)" ON)
option(OPTIONS_BUILD_TESTS "Build native differential-oracle tests"        OFF)

# --- portable core (no windows.h; builds natively AND under mingw) ---
add_library(options_core STATIC
    src/core/config.cpp
    src/core/mod_scan.cpp
    src/core/video_modes.cpp)
target_include_directories(options_core PUBLIC src)
target_compile_options(options_core PRIVATE -finput-charset=UTF-8)

if(OPTIONS_BUILD_APP)
    enable_language(RC)
    add_compile_options($<$<COMPILE_LANGUAGE:CXX>:-finput-charset=UTF-8>)
    set(CMAKE_RC_FLAGS "${CMAKE_RC_FLAGS} --codepage=65001")

    add_executable(Options WIN32
        src/main.cpp
        src/win32/main_dialog.cpp
        src/win32/pages.cpp
        src/win32/video_enum.cpp
        src/win32/win_util.cpp
        src/win32/debug_log.cpp
        resources/Options.rc)
    target_include_directories(Options PRIVATE src resources)
    target_compile_definitions(Options PRIVATE UNICODE _UNICODE)
    target_link_libraries(Options PRIVATE options_core comctl32 shell32 gdi32 user32 ole32)
    target_link_options(Options PRIVATE
        -mwindows -static -static-libgcc -static-libstdc++)
    set_target_properties(Options PROPERTIES
        RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
endif()

if(OPTIONS_BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
