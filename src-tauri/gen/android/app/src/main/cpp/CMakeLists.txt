cmake_minimum_required(VERSION 3.22.1)
project(llama_mtmd_jni LANGUAGES CXX C)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

set(LLAMA_CPP_DIR "" CACHE PATH "Optional local path to llama.cpp checkout for direct static linking")
option(RTMAGA_SKIP_LLAMA_FETCH "Skip automatic FetchContent download of llama.cpp b12808" OFF)
option(RTMAGA_ANDROID_VULKAN "Enable GGML_VULKAN on Android when host shader toolchain is available" ON)

add_library(llama_mtmd_jni SHARED
    llama_mtmd_jni.cpp
)

find_library(ANDROID_LOG_LIB log)
find_library(DL_LIB dl)

target_compile_options(llama_mtmd_jni PRIVATE
    -Wall
    -Wextra
    -Werror=return-type
    -fvisibility=hidden
)

# 16KB ELF segment alignment for Android 15+ (API 35+) devices, dead-code elimination,
# identical code folding, and static-archive symbol hiding (keeps only JNIEXPORT symbols).
target_link_options(llama_mtmd_jni PRIVATE
    "-Wl,-z,max-page-size=16384"
    "-Wl,--gc-sections"
    "-Wl,--exclude-libs,ALL"
    "-Wl,--icf=safe"
)
if(NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
    target_compile_options(llama_mtmd_jni PRIVATE -Oz -flto=thin)
    target_link_options(llama_mtmd_jni PRIVATE "-flto=thin" "-Wl,--strip-all")
endif()

find_package(Vulkan QUIET)
if(Vulkan_FOUND)
    target_compile_definitions(llama_mtmd_jni PRIVATE RTMAGA_HAS_VULKAN_HEADERS=1)
    if(Vulkan_INCLUDE_DIRS)
        target_include_directories(llama_mtmd_jni PRIVATE ${Vulkan_INCLUDE_DIRS})
    endif()
endif()

set(RTMAGA_LLAMA_SRC "")
if(LLAMA_CPP_DIR AND EXISTS "${LLAMA_CPP_DIR}/CMakeLists.txt")
    set(RTMAGA_LLAMA_SRC "${LLAMA_CPP_DIR}")
    message(STATUS "RtMaga JNI: Using local llama.cpp at ${RTMAGA_LLAMA_SRC}")
elseif(NOT RTMAGA_SKIP_LLAMA_FETCH)
    include(FetchContent)
    message(STATUS "RtMaga JNI: Fetching pinned llama.cpp b12808 (ed2153e708de813c35559102aed43b3085179c27)")
    set(_RTMAGA_FETCH_ARGS
        URL "https://github.com/ggml-org/llama.cpp/archive/ed2153e708de813c35559102aed43b3085179c27.tar.gz"
    )
    if(CMAKE_VERSION VERSION_GREATER_EQUAL "3.24")
        list(APPEND _RTMAGA_FETCH_ARGS DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
    endif()
    FetchContent_Declare(llama_cpp_src ${_RTMAGA_FETCH_ARGS})
    FetchContent_GetProperties(llama_cpp_src)
    if(NOT llama_cpp_src_POPULATED)
        FetchContent_Populate(llama_cpp_src)
    endif()
    if(EXISTS "${llama_cpp_src_SOURCE_DIR}/CMakeLists.txt")
        set(RTMAGA_LLAMA_SRC "${llama_cpp_src_SOURCE_DIR}")
    endif()
endif()

if(RTMAGA_LLAMA_SRC AND EXISTS "${RTMAGA_LLAMA_SRC}/CMakeLists.txt")
    message(STATUS "RtMaga JNI: Linking llama.cpp + mtmd statically from ${RTMAGA_LLAMA_SRC}")
    set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
    set(CMAKE_C_VISIBILITY_PRESET hidden)
    set(CMAKE_CXX_VISIBILITY_PRESET hidden)
    set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)
    set(LLAMA_BUILD_TESTS OFF CACHE BOOL "" FORCE)
    set(LLAMA_BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
    set(LLAMA_BUILD_TOOLS ON CACHE BOOL "" FORCE)
    set(LLAMA_BUILD_COMMON ON CACHE BOOL "" FORCE)
    set(LLAMA_BUILD_SERVER OFF CACHE BOOL "" FORCE)
    set(LLAMA_CURL OFF CACHE BOOL "" FORCE)
    set(LLAMA_HTTPLIB OFF CACHE BOOL "" FORCE)
    set(MTMD_VIDEO OFF CACHE BOOL "" FORCE)
    set(GGML_OPENMP OFF CACHE BOOL "" FORCE)
    set(GGML_NATIVE OFF CACHE BOOL "" FORCE)
    set(GGML_BACKEND_DL OFF CACHE BOOL "" FORCE)
    set(GGML_CPU_ALL_VARIANTS OFF CACHE BOOL "" FORCE)

    set(RTMAGA_VULKAN_ENABLED OFF)
    if(RTMAGA_ANDROID_VULKAN AND Vulkan_FOUND)
        if(NOT Vulkan_GLSLC_EXECUTABLE AND DEFINED ANDROID_NDK)
            find_program(RTMAGA_NDK_GLSLC
                NAMES glslc glslc.exe
                PATHS
                    "${ANDROID_NDK}/shader-tools/windows-x86_64"
                    "${ANDROID_NDK}/shader-tools/linux-x86_64"
                    "${ANDROID_NDK}/shader-tools/darwin-x86_64"
                NO_DEFAULT_PATH
            )
            if(RTMAGA_NDK_GLSLC)
                set(Vulkan_GLSLC_EXECUTABLE "${RTMAGA_NDK_GLSLC}" CACHE FILEPATH "" FORCE)
            endif()
        endif()

        # ggml-vulkan cross-compilation builds a host vulkan-shaders-gen tool via ExternalProject.
        if(CMAKE_HOST_SYSTEM_NAME STREQUAL "Windows")
            find_program(_RTMAGA_HOST_C_COMPILER NAMES cl gcc clang NO_CMAKE_FIND_ROOT_PATH)
            find_program(_RTMAGA_HOST_CXX_COMPILER NAMES cl g++ clang++ NO_CMAKE_FIND_ROOT_PATH)
        else()
            find_program(_RTMAGA_HOST_C_COMPILER NAMES gcc clang NO_CMAKE_FIND_ROOT_PATH)
            find_program(_RTMAGA_HOST_CXX_COMPILER NAMES g++ clang++ NO_CMAKE_FIND_ROOT_PATH)
        endif()

        # Resolve SPIRV-Headers: Android NDK bundles spirv/unified1/spirv.hpp under shaderc
        # without a CMake config package, so synthesize SPIRV-HeadersConfig.cmake when needed.
        set(_RTMAGA_SPIRV_READY OFF)
        find_package(SPIRV-Headers CONFIG QUIET)
        if(SPIRV-Headers_FOUND)
            set(_RTMAGA_SPIRV_READY ON)
        elseif(DEFINED ANDROID_NDK)
            set(_RTMAGA_NDK_SPIRV_INC
                "${ANDROID_NDK}/sources/third_party/shaderc/third_party/spirv-tools/external/spirv-headers/include"
            )
            if(EXISTS "${_RTMAGA_NDK_SPIRV_INC}/spirv/unified1/spirv.hpp")
                set(_RTMAGA_SPIRV_CFG_DIR "${CMAKE_BINARY_DIR}/rtmaga_spirv_headers_cmake")
                file(MAKE_DIRECTORY "${_RTMAGA_SPIRV_CFG_DIR}")
                file(WRITE "${_RTMAGA_SPIRV_CFG_DIR}/SPIRV-HeadersConfig.cmake"
                    "if(NOT TARGET SPIRV-Headers::SPIRV-Headers)\n"
                    "  add_library(SPIRV-Headers::SPIRV-Headers INTERFACE IMPORTED)\n"
                    "  set_target_properties(SPIRV-Headers::SPIRV-Headers PROPERTIES\n"
                    "    INTERFACE_INCLUDE_DIRECTORIES \"${_RTMAGA_NDK_SPIRV_INC}\")\n"
                    "endif()\n"
                )
                set(SPIRV-Headers_DIR "${_RTMAGA_SPIRV_CFG_DIR}" CACHE PATH "" FORCE)
                list(APPEND CMAKE_FIND_ROOT_PATH "${_RTMAGA_SPIRV_CFG_DIR}")
                set(_RTMAGA_SPIRV_READY ON)
            endif()
        endif()

        # Resolve Vulkan-Hpp (vulkan/vulkan.hpp): Android NDK only ships Vulkan C headers,
        # so fetch the Vulkan-Hpp tag matching the NDK's exact VK_HEADER_VERSION.
        set(_RTMAGA_VULKAN_HPP_READY OFF)
        set(_RTMAGA_VULKAN_HPP_INC "")
        foreach(_vk_inc IN LISTS Vulkan_INCLUDE_DIRS)
            if(EXISTS "${_vk_inc}/vulkan/vulkan.hpp")
                set(_RTMAGA_VULKAN_HPP_READY ON)
                break()
            endif()
        endforeach()
        if(NOT _RTMAGA_VULKAN_HPP_READY AND NOT RTMAGA_SKIP_LLAMA_FETCH)
            set(_RTMAGA_VK_API_MAJ "1")
            set(_RTMAGA_VK_API_MIN "3")
            set(_RTMAGA_VK_HDR_VER "275")
            foreach(_vk_inc IN LISTS Vulkan_INCLUDE_DIRS)
                if(EXISTS "${_vk_inc}/vulkan/vulkan_core.h")
                    file(STRINGS "${_vk_inc}/vulkan/vulkan_core.h" _vk_ver_lines
                        REGEX "^#define VK_HEADER_VERSION(_COMPLETE)?[ \t]+"
                    )
                    foreach(_line IN LISTS _vk_ver_lines)
                        if(_line MATCHES "^#define VK_HEADER_VERSION[ \t]+([0-9]+)")
                            set(_RTMAGA_VK_HDR_VER "${CMAKE_MATCH_1}")
                        elseif(_line MATCHES "VK_MAKE_API_VERSION\\(0,[ \t]*([0-9]+),[ \t]*([0-9]+),")
                            set(_RTMAGA_VK_API_MAJ "${CMAKE_MATCH_1}")
                            set(_RTMAGA_VK_API_MIN "${CMAKE_MATCH_2}")
                        endif()
                    endforeach()
                    break()
                endif()
            endforeach()
            set(_RTMAGA_VULKAN_HPP_TAG "v${_RTMAGA_VK_API_MAJ}.${_RTMAGA_VK_API_MIN}.${_RTMAGA_VK_HDR_VER}")
            include(FetchContent)
            message(STATUS "RtMaga JNI: Fetching Vulkan-Hpp ${_RTMAGA_VULKAN_HPP_TAG} to match NDK Vulkan C headers")
            set(_RTMAGA_VKHPP_ARGS
                URL "https://github.com/KhronosGroup/Vulkan-Hpp/archive/refs/tags/${_RTMAGA_VULKAN_HPP_TAG}.tar.gz"
            )
            if(CMAKE_VERSION VERSION_GREATER_EQUAL "3.24")
                list(APPEND _RTMAGA_VKHPP_ARGS DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
            endif()
            FetchContent_Declare(vulkan_hpp_src ${_RTMAGA_VKHPP_ARGS})
            FetchContent_GetProperties(vulkan_hpp_src)
            if(NOT vulkan_hpp_src_POPULATED)
                FetchContent_Populate(vulkan_hpp_src)
            endif()
            if(EXISTS "${vulkan_hpp_src_SOURCE_DIR}/vulkan/vulkan.hpp")
                set(_RTMAGA_VULKAN_HPP_INC "${vulkan_hpp_src_SOURCE_DIR}")
                set(_RTMAGA_VULKAN_HPP_READY ON)
            endif()
        endif()

        if(Vulkan_GLSLC_EXECUTABLE AND _RTMAGA_HOST_C_COMPILER AND _RTMAGA_HOST_CXX_COMPILER
           AND _RTMAGA_SPIRV_READY AND _RTMAGA_VULKAN_HPP_READY)
            if(_RTMAGA_VULKAN_HPP_INC)
                set_property(TARGET Vulkan::Vulkan APPEND PROPERTY
                    INTERFACE_INCLUDE_DIRECTORIES "${_RTMAGA_VULKAN_HPP_INC}"
                )
            endif()
            set(GGML_VULKAN ON CACHE BOOL "" FORCE)
            set(RTMAGA_VULKAN_ENABLED ON)
            message(STATUS "RtMaga JNI: GGML_VULKAN=ON (glslc=${Vulkan_GLSLC_EXECUTABLE}, host_cxx=${_RTMAGA_HOST_CXX_COMPILER})")
        else()
            set(GGML_VULKAN OFF CACHE BOOL "" FORCE)
            message(STATUS "RtMaga JNI: Vulkan prerequisites incomplete (glslc=${Vulkan_GLSLC_EXECUTABLE}, host_cxx=${_RTMAGA_HOST_CXX_COMPILER}, spirv=${_RTMAGA_SPIRV_READY}, vulkan_hpp=${_RTMAGA_VULKAN_HPP_READY}); falling back to ARM64 CPU backend (GGML_VULKAN=OFF)")
        endif()
    else()
        set(GGML_VULKAN OFF CACHE BOOL "" FORCE)
        message(STATUS "RtMaga JNI: Building optimized ARM64 CPU backend (GGML_VULKAN=OFF)")
    endif()

    add_subdirectory("${RTMAGA_LLAMA_SRC}" "${CMAKE_BINARY_DIR}/llama_cpp" EXCLUDE_FROM_ALL)

    # Optimize control-plane and host Vulkan glue for size + ThinLTO so libllama_mtmd_jni.so
    # stays comfortably under the 50 MB Android AI footprint budget while ggml-cpu keeps -O3.
    if(NOT CMAKE_BUILD_TYPE STREQUAL "Debug")
        foreach(_size_target IN ITEMS llama mtmd ggml ggml-base ggml-vulkan)
            if(TARGET ${_size_target})
                target_compile_options(${_size_target} PRIVATE -Oz -flto=thin)
            endif()
        endforeach()
    endif()

    target_compile_definitions(llama_mtmd_jni PRIVATE RTMAGA_HAS_LLAMA_CPP=1)
    if(RTMAGA_VULKAN_ENABLED)
        target_compile_definitions(llama_mtmd_jni PRIVATE RTMAGA_VULKAN_COMPILED=1)
    endif()
    target_include_directories(llama_mtmd_jni PRIVATE
        "${RTMAGA_LLAMA_SRC}/include"
        "${RTMAGA_LLAMA_SRC}/ggml/include"
        "${RTMAGA_LLAMA_SRC}/tools/mtmd"
    )
    target_link_libraries(llama_mtmd_jni PRIVATE
        llama
        mtmd
        ${ANDROID_LOG_LIB}
        ${DL_LIB}
    )
    if(RTMAGA_VULKAN_ENABLED)
        target_link_libraries(llama_mtmd_jni PRIVATE Vulkan::Vulkan)
    endif()
else()
    message(STATUS "RtMaga JNI: llama.cpp source unavailable; building dynamic dlopen bridge")
    target_link_libraries(llama_mtmd_jni PRIVATE
        ${ANDROID_LOG_LIB}
        ${DL_LIB}
    )
endif()
