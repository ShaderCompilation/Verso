/* FreeType's ftsystem.c for Windows, where fopen() reads a path in the system's
   code page, takes no long one, and keeps the open file from being replaced.
   crengine passes a font's path in UTF-8; build.rs adds this function to its
   lvstream.cpp, beside the one it opens its own files with. */
#include <ft2build.h>
#include FT_CONFIG_STANDARD_LIBRARY_H

FILE*  versoOpenFont( const char*  path );

#undef  ft_fopen
#define ft_fopen( path, mode )  versoOpenFont( path )

#include "../../../third_party/freetype/src/base/ftsystem.c"
