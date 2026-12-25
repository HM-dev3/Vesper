cmake_minimum_required(VERSION 3.13)
project(runner LANGUAGES CXX)

# Define the application target. To change its name, change BINARY_NAME in the
# top-level CMakeLists.txt, not the value here, or `flutter run` will no longer
# work.
#
# Any new source files that you add to the application should be added here.
add_executable(${BINARY_NAME}
  "main.cc"
  "my_application.cc"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
)

# Apply the standard set of build settings. This can be removed for applications
# that need different build settings.
apply_standard_settings(${BINARY_NAME})

# Add preprocessor definitions for the application ID.
add_definitions(-DAPPLICATION_ID="${APPLICATION_ID}")

# Add dependency libraries. Add any application-specific dependencies here.
target_link_libraries(${BINARY_NAME} PRIVATE flutter)
target_link_libraries(${BINARY_NAME} PRIVATE PkgConfig::GTK)

target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}")

# Parent linux/CMakeLists.txt sets VPN_* variables before add_subdirectory.
set_target_properties(${BINARY_NAME}
  PROPERTIES
  RUNTIME_OUTPUT_DIRECTORY "${VPN_STAGE_DIR}"
)

add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}"
    "-DFLUTTER_BUILD_MODE=$<CONFIG>"
    "-DRUST_CORE_DIR=${VPN_CORE_DIR}"
    "-DCARGO_TARGET_DIR=${VPN_CORE_TARGET_DIR}"
    "-DDEST_DIR=$<TARGET_FILE_DIR:${BINARY_NAME}>"
    -P "${CMAKE_CURRENT_LIST_DIR}/../build_rust.cmake"
  COMMENT "Building and staging libvpn_core.so"
  VERBATIM
)
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_ENGINE}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/sing-box"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_ADBLOCK}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/adblock.srs"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_DIRECT_RU}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/direct-ru.srs"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_DIRECT_IR}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/direct-ir.srs"
  COMMENT "Staging checksum-verified sing-box and bundled rule-sets"
  VERBATIM
)

