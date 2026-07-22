# Native unit + differential-oracle tests for mllfs_core (no windows.h, no VM).
# Each test is a tiny main() returning 0 (pass) / 1 (fail) / 2 (skipped).

add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE mllfs_core)
add_test(NAME core_smoke COMMAND core_smoke)

# --- unit tests (reference vectors / crafted fixtures) ---
add_executable(zipcrypto_test zipcrypto_test.cpp)
target_link_libraries(zipcrypto_test PRIVATE mllfs_core)
add_test(NAME zipcrypto COMMAND zipcrypto_test)

add_executable(inflate_test inflate_test.cpp)
target_link_libraries(inflate_test PRIVATE mllfs_core)
add_test(NAME inflate COMMAND inflate_test)

add_executable(zip_archive_test zip_archive_test.cpp)
target_link_libraries(zip_archive_test PRIVATE mllfs_core)
add_test(NAME zip_archive COMMAND zip_archive_test ${CMAKE_CURRENT_SOURCE_DIR}/data/tiny.zip)

add_executable(fs_path_test fs_path_test.cpp)
target_link_libraries(fs_path_test PRIVATE mllfs_core)
add_test(NAME fs_path COMMAND fs_path_test)

add_executable(mask_test mask_test.cpp)
target_link_libraries(mask_test PRIVATE mllfs_core)
add_test(NAME mask COMMAND mask_test)

# --- harness self-test: full read path on a committed encrypted pak (hermetic) ---
add_executable(pak_read_selftest pak_read_selftest.cpp)
target_link_libraries(pak_read_selftest PRIVATE mllfs_core)
add_test(NAME pak_read_selftest
         COMMAND pak_read_selftest ${CMAKE_CURRENT_SOURCE_DIR}/data/enc_tiny.pak)

# --- PRIMARY oracle: byte-exact vs Data_unpacked/ (skips cleanly if paks absent) ---
add_executable(data_unpacked_oracle_test data_unpacked_oracle_test.cpp)
target_link_libraries(data_unpacked_oracle_test PRIVATE mllfs_core)
add_test(NAME data_unpacked_oracle COMMAND data_unpacked_oracle_test)
set_tests_properties(data_unpacked_oracle PROPERTIES
    SKIP_RETURN_CODE 2)   # returns 2 when the game paks aren't mounted -> ctest marks it skipped
