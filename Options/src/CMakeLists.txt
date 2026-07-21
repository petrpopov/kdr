cmake_minimum_required(VERSION 3.16)
project(Options CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Windows GUI subsystem (WinMain, no console)
add_executable(Options WIN32
    main.cpp
    config.cpp
    Options.rc
)

if(MINGW)
    # windres builds the .rc; treat it as UTF-8
    set(CMAKE_RC_FLAGS "${CMAKE_RC_FLAGS} --codepage=65001")
endif()

target_link_libraries(Options PRIVATE comctl32 shell32 user32 gdi32)
