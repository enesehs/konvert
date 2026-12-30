cmake_minimum_required(VERSION 3.16)
project(konvert-dolphin-plugin LANGUAGES CXX)

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
    set(CMAKE_BUILD_TYPE Release CACHE STRING "Build type" FORCE)
endif()

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(CMAKE_AUTOMOC ON)

find_package(Qt6 REQUIRED COMPONENTS Core Gui Widgets)
find_package(KF6CoreAddons REQUIRED)
find_package(KF6KIO REQUIRED)

include(GNUInstallDirs)
set(KONVERT_PLUGIN_INSTALL_DIR "${CMAKE_INSTALL_LIBDIR}/qt6/plugins/kf6/kfileitemaction"
    CACHE PATH "Install directory for the KDE Plasma 6 Dolphin file item action plugin")

add_library(konvertfileitemaction MODULE
    konvertfileitemaction.cpp
    konvertfileitemaction.h
    config_reader.cpp
    config_reader.h
    actions_data.h
)

set_target_properties(konvertfileitemaction PROPERTIES
    PREFIX ""
    CXX_VISIBILITY_PRESET hidden
    VISIBILITY_INLINES_HIDDEN ON
)

target_compile_definitions(konvertfileitemaction PRIVATE
    KPLUGINFACTORY_PLUGIN_CLASS_INTERNAL_NAME=konvertfileitemaction_factory
)

target_compile_options(konvertfileitemaction PRIVATE
    $<$<CXX_COMPILER_ID:GNU,Clang>:-Wall -Wextra -Wpedantic>
)

target_link_libraries(konvertfileitemaction PRIVATE
    Qt6::Core
    Qt6::Gui
    Qt6::Widgets
    KF6::CoreAddons
    KF6::KIOCore
    KF6::KIOWidgets
)

include(CheckIPOSupported)
check_ipo_supported(RESULT konvert_dolphin_ipo_ok OUTPUT konvert_dolphin_ipo_err)
if(konvert_dolphin_ipo_ok)
    set_property(TARGET konvertfileitemaction PROPERTY INTERPROCEDURAL_OPTIMIZATION_RELEASE TRUE)
endif()

install(TARGETS konvertfileitemaction
    LIBRARY DESTINATION "${KONVERT_PLUGIN_INSTALL_DIR}"
)
