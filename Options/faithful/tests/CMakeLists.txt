# Native differential-oracle tests for options_core (no windows.h).
add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE options_core)
add_test(NAME core_smoke COMMAND core_smoke)

add_executable(config_roundtrip_test config_roundtrip_test.cpp)
target_link_libraries(config_roundtrip_test PRIVATE options_core)
add_test(NAME config_roundtrip COMMAND config_roundtrip_test)
