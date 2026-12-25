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
if(NOT CARGO_EXECUTABLE AND DEFINED ENV{HOME})
  find_program(CARGO_EXECUTABLE cargo HINTS "$ENV{HOME}/.cargo/bin")
endif()
if(NOT CARGO_EXECUTABLE)
  message(FATAL_ERROR "cargo was not found on PATH; install Rust (https://rustup.rs) to build vpn_core")
endif()

if(NOT DEFINED CARGO_TARGET_DIR OR CARGO_TARGET_DIR STREQUAL "")
  if(DEFINED ENV{CARGO_TARGET_DIR} AND NOT "$ENV{CARGO_TARGET_DIR}" STREQUAL "")
    set(CARGO_TARGET_DIR "$ENV{CARGO_TARGET_DIR}")
  else()
    set(CARGO_TARGET_DIR "${CMAKE_CURRENT_LIST_DIR}/../../target")
  endif()
endif()

if(NOT DEFINED RUST_CORE_DIR OR RUST_CORE_DIR STREQUAL "")
  set(RUST_CORE_DIR "${CMAKE_CURRENT_LIST_DIR}/../../rust_core")
endif()
message(STATUS "Building libvpn_core.so (${CARGO_PROFILE}) from ${RUST_CORE_DIR}")
execute_process(
  COMMAND "${CARGO_EXECUTABLE}" build
    --manifest-path "${RUST_CORE_DIR}/Cargo.toml"
    --package vpn_core
    --features ffi
    --lib
    ${CARGO_MODE_ARGS}
    --target-dir "${CARGO_TARGET_DIR}"
  RESULT_VARIABLE CARGO_RESULT
  OUTPUT_VARIABLE CARGO_OUTPUT
  ERROR_VARIABLE CARGO_ERROR
)
if(NOT CARGO_RESULT EQUAL 0)
  message(FATAL_ERROR "cargo build failed:\n${CARGO_OUTPUT}\n${CARGO_ERROR}")
endif()

set(SO_PATH "${CARGO_TARGET_DIR}/${CARGO_PROFILE}/libvpn_core.so")
if(NOT EXISTS "${SO_PATH}")
  message(FATAL_ERROR "expected Rust dylib at ${SO_PATH}")
endif()

file(MAKE_DIRECTORY "${DEST_DIR}")
execute_process(
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${SO_PATH}" "${DEST_DIR}/libvpn_core.so"
  RESULT_VARIABLE COPY_RESULT
)
if(NOT COPY_RESULT EQUAL 0)
  message(FATAL_ERROR "failed to stage libvpn_core.so into ${DEST_DIR}")
endif()
message(STATUS "libvpn_core.so staged at ${DEST_DIR}")
