/* libjpeg-turbo configuration (replaces the CMake-generated jconfig.h). */
#define JPEG_LIB_VERSION  62
#define LIBJPEG_TURBO_VERSION  3.2.0
#define LIBJPEG_TURBO_VERSION_NUMBER  3002000
#define D_ARITH_CODING_SUPPORTED 1
#define MEM_SRCDST_SUPPORTED  1
/* build.rs sets VERSO_JPEG_NEON for verso_jpeg alone (aarch64): WITH_SIMD
   changes libjpeg's internal types, which its users must not see. */
#ifdef VERSO_JPEG_NEON
#define WITH_SIMD 1
#endif
#ifndef BITS_IN_JSAMPLE
#define BITS_IN_JSAMPLE  8
#endif
#ifdef _WIN32
/* As upstream's: the types windows.h may already have defined. */
#ifndef __RPCNDR_H__
typedef unsigned char boolean;
#endif
#define HAVE_BOOLEAN
#if !(defined(_BASETSD_H_) || defined(_BASETSD_H))
typedef short INT16;
typedef signed int INT32;
#endif
#define XMD_H
#endif
