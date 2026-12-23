if(NOT DEFINED FLUTTER_BUILD_MODE)
  set(FLUTTER_BUILD_MODE "Debug")
endif()

if(FLUTTER_BUILD_MODE STREQUAL "Debug")
  set(CARGO_PROFILE "debug")
  set(CARGO_MODE_ARGS "")
else()
  set(CARGO_PROFILE "release")
  set(CARGO_MODE_ARGS "--release")
endif()

find_program(CARGO_EXECUTABLE cargo)
if(NOT CARGO_EXECUTABLE)
  message(FATAL_ERROR "cargo was not found on PATH; install Rust (https://rustup.rs) to build vpn_core")
endif()

message(STATUS "Building vpn_core.dll (${CARGO_PROFILE}) from ${RUST_CORE_DIR}")
execute_process(
  COMMAND "${CARGO_EXECUTABLE}" build
    --manifest-path "${RUST_CORE_DIR}/Cargo.toml"
    --package vpn_core
    --features ffi
    ${CARGO_MODE_ARGS}
    --target-dir "${CARGO_TARGET_DIR}"
  RESULT_VARIABLE CARGO_RESULT
  OUTPUT_VARIABLE CARGO_OUTPUT
  ERROR_VARIABLE CARGO_ERROR
)
if(NOT CARGO_RESULT EQUAL 0)
  message(FATAL_ERROR "cargo build failed:\n${CARGO_OUTPUT}\n${CARGO_ERROR}")
endif()

set(DLL_PATH "${CARGO_TARGET_DIR}/${CARGO_PROFILE}/vpn_core.dll")
if(NOT EXISTS "${DLL_PATH}")
  message(FATAL_ERROR "expected Rust dylib at ${DLL_PATH}")
endif()

file(MAKE_DIRECTORY "${DEST_DIR}")
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${DLL_PATH}" "${DEST_DIR}/vpn_core.dll"
  RESULT_VARIABLE COPY_RESULT
)
if(NOT COPY_RESULT EQUAL 0)
  message(FATAL_ERROR "failed to stage vpn_core.dll into ${DEST_DIR}")
endif()
message(STATUS "vpn_core.dll staged at ${DEST_DIR}")
