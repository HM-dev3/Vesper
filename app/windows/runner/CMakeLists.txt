cmake_minimum_required(VERSION 3.14)
project(runner LANGUAGES CXX)

add_executable(${BINARY_NAME} WIN32
  "flutter_window.cpp"
  "main.cpp"
  "utils.cpp"
  "win32_window.cpp"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
  "Runner.rc"
  "runner.exe.manifest"
)

apply_standard_settings(${BINARY_NAME})

target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION=\"${FLUTTER_VERSION}\"")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_MAJOR=${FLUTTER_VERSION_MAJOR}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_MINOR=${FLUTTER_VERSION_MINOR}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_PATCH=${FLUTTER_VERSION_PATCH}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_BUILD=${FLUTTER_VERSION_BUILD}")

target_compile_definitions(${BINARY_NAME} PRIVATE "NOMINMAX")

target_link_libraries(${BINARY_NAME} PRIVATE flutter flutter_wrapper_app)
target_link_libraries(${BINARY_NAME} PRIVATE "dwmapi.lib")
target_link_libraries(${BINARY_NAME} PRIVATE "shell32.lib")
target_link_libraries(${BINARY_NAME} PRIVATE "wtsapi32.lib")
target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}")

add_dependencies(${BINARY_NAME} flutter_assemble)

set(VPN_CORE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../rust_core")
set(VPN_CORE_TARGET_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../target")
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}"
    "-DFLUTTER_BUILD_MODE=$<CONFIG>"
    "-DRUST_CORE_DIR=${VPN_CORE_DIR}"
    "-DCARGO_TARGET_DIR=${VPN_CORE_TARGET_DIR}"
    "-DDEST_DIR=$<TARGET_FILE_DIR:${BINARY_NAME}>"
    -P "${CMAKE_CURRENT_SOURCE_DIR}/../build_rust.cmake"
  COMMENT "Building and staging vpn_core Rust dylib"
  VERBATIM
)

set(VPN_ENGINE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../tool/vendor/windows-amd64")
set(VPN_ENGINE "${VPN_ENGINE_DIR}/sing-box.exe")
set(VPN_ENGINE_SHA256 "60b7336156e510111d69ebe58a82d3cef4f96450ee1c4aa65927bd2c4bf4f663")
if(NOT EXISTS "${VPN_ENGINE}")
  message(FATAL_ERROR "sing-box.exe is not staged. Run app/tool/fetch_singbox_binaries.ps1 first.")
endif()
file(SHA256 "${VPN_ENGINE}" VPN_ENGINE_ACTUAL_SHA256)
if(NOT VPN_ENGINE_ACTUAL_SHA256 STREQUAL VPN_ENGINE_SHA256)
  message(FATAL_ERROR "sing-box.exe checksum mismatch: ${VPN_ENGINE_ACTUAL_SHA256}")
endif()
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_ENGINE}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/sing-box.exe"
  COMMENT "Staging checksum-verified sing-box.exe"
  VERBATIM
)

set(VPN_WINTUN "${VPN_ENGINE_DIR}/wintun.dll")
set(VPN_WINTUN_SHA256 "e5da8447dc2c320edc0fc52fa01885c103de8c118481f683643cacc3220dafce")
if(NOT EXISTS "${VPN_WINTUN}")
  message(FATAL_ERROR "wintun.dll is not staged. Run app/tool/fetch_singbox_binaries.ps1 first.")
endif()
file(SHA256 "${VPN_WINTUN}" VPN_WINTUN_ACTUAL_SHA256)
if(NOT VPN_WINTUN_ACTUAL_SHA256 STREQUAL VPN_WINTUN_SHA256)
  message(FATAL_ERROR "wintun.dll checksum mismatch: ${VPN_WINTUN_ACTUAL_SHA256}")
endif()
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_WINTUN}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/wintun.dll"
  COMMENT "Staging checksum-verified wintun.dll"
  VERBATIM
)

set(VPN_ADBLOCK "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/shield/adblock.srs")
if(EXISTS "${VPN_ADBLOCK}")
  add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_ADBLOCK}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/adblock.srs"
    COMMENT "Staging the bundled ad-block ruleset"
    VERBATIM
  )
endif()

set(VPN_DIRECT_RU "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/rulesets/direct-ru.srs")
set(VPN_DIRECT_IR "${CMAKE_CURRENT_SOURCE_DIR}/../../assets/rulesets/direct-ir.srs")
if(NOT EXISTS "${VPN_DIRECT_RU}" OR NOT EXISTS "${VPN_DIRECT_IR}")
  message(FATAL_ERROR "Regional direct rule-sets are not staged in app/assets/rulesets.")
endif()
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_DIRECT_RU}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/direct-ru.srs"
  COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${VPN_DIRECT_IR}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/direct-ir.srs"
  COMMENT "Staging the regional direct rule-sets"
  VERBATIM
)
