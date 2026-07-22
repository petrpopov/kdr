cmake_minimum_required(VERSION 3.21)
project(mll_fs_faithful CXX C)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(MLLFS_BUILD_DLL   "Build the Windows mll_fs.dll facade (requires mingw)" ON)
option(MLLFS_BUILD_TESTS "Build native differential-oracle + unit tests"       OFF)

# --- vendored miniz: raw-DEFLATE decode (byte-identical to the engine's zlib inflate) ---
add_library(miniz STATIC third_party/miniz/miniz.c)
target_include_directories(miniz PUBLIC third_party/miniz)
target_compile_definitions(miniz PUBLIC
    MINIZ_NO_STDIO MINIZ_NO_TIME MINIZ_NO_ARCHIVE_APIS MINIZ_NO_ZLIB_COMPATIBLE_NAMES)

# --- portable core (no windows.h; builds natively AND under mingw) ---
add_library(mllfs_core STATIC
    src/core/zipcrypto.cpp
    src/core/inflate.cpp
    src/core/zip_archive.cpp
    src/core/pak_reader.cpp
    src/core/fs_path.cpp
    src/core/mask.cpp)
target_include_directories(mllfs_core PUBLIC src)
target_link_libraries(mllfs_core PUBLIC miniz)

if(MLLFS_BUILD_DLL)
    add_library(mll_fs SHARED
        src/win32/dll_main.cpp
        src/win32/mllfs_api.cpp)
    target_include_directories(mll_fs PRIVATE src)
    target_link_libraries(mll_fs PRIVATE mllfs_core)
    target_link_options(mll_fs PRIVATE -static -static-libgcc -static-libstdc++)
    set_target_properties(mll_fs PROPERTIES PREFIX "" OUTPUT_NAME "mll_fs"
        RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
endif()

if(MLLFS_BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
