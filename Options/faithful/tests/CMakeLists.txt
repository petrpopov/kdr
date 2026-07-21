# Native differential-oracle tests for options_core (no windows.h).
add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE options_core)
add_test(NAME core_smoke COMMAND core_smoke)

add_executable(config_roundtrip_test config_roundtrip_test.cpp)
target_link_libraries(config_roundtrip_test PRIVATE options_core)
add_test(NAME config_roundtrip COMMAND config_roundtrip_test)

# Differential oracle vs a genuine system.cfg captured from the original game. No such
# capture exists yet (see tests/data/reference_system.cfg) — the test binary detects the
# placeholder itself and reports "reference unavailable — skipped" until a real reference
# is dropped in.
add_executable(config_reference_test config_reference_test.cpp)
target_link_libraries(config_reference_test PRIVATE options_core)
add_test(NAME config_reference
         COMMAND config_reference_test ${CMAKE_CURRENT_SOURCE_DIR}/data/reference_system.cfg)

# Differential oracle for mod_scan: a prepared tests/data/Mods/DemoMod/info.txt (CP1251)
# must decode to known UTF-8 fields, validating the CP1251->UTF-8 table end-to-end.
add_executable(mod_scan_test mod_scan_test.cpp)
target_link_libraries(mod_scan_test PRIVATE options_core)
add_test(NAME mod_scan COMMAND mod_scan_test ${CMAKE_CURRENT_SOURCE_DIR}/data)
