/* libjpeg-turbo internal configuration (replaces the CMake-generated file). */
#define BUILD  "verso"
#undef inline
#ifdef _MSC_VER
#define HIDDEN
#define INLINE  __forceinline
#define THREAD_LOCAL  __declspec(thread)
#else
#define HIDDEN  __attribute__((visibility("hidden")))
#define INLINE  __inline__ __attribute__((always_inline))
#define THREAD_LOCAL  __thread
#endif
#define PACKAGE_NAME  "libjpeg-turbo"
#define VERSION  "3.2.0"
#if (defined(__SIZEOF_SIZE_T__) && __SIZEOF_SIZE_T__ == 8) || defined(_WIN64)
#define SIZEOF_SIZE_T  8
#else
#define SIZEOF_SIZE_T  4
#endif
#ifndef _MSC_VER
#define HAVE_BUILTIN_CTZL
#endif
#if defined(__has_attribute)
#if __has_attribute(fallthrough)
#define FALLTHROUGH  __attribute__((fallthrough));
#else
#define FALLTHROUGH
#endif
#else
#define FALLTHROUGH
#endif
#ifndef BITS_IN_JSAMPLE
#define BITS_IN_JSAMPLE  8
#endif
#undef C_ARITH_CODING_SUPPORTED
#undef D_ARITH_CODING_SUPPORTED
#undef WITH_SIMD
#if BITS_IN_JSAMPLE == 8
#define D_ARITH_CODING_SUPPORTED 1
#ifdef VERSO_JPEG_NEON
#define WITH_SIMD 1
#define SIMD_ARCHITECTURE  ARM64
#endif
#endif
