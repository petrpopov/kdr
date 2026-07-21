# Native differential-oracle tests for options_core (no windows.h).
add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE options_core)
add_test(NAME core_smoke COMMAND core_smoke)
