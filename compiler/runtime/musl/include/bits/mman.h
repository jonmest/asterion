#if defined(__x86_64__)
#include "x86_64/mman.h"
#elif defined(__aarch64__)
#include "aarch64/mman.h"
#else
#error "there are headers for x86_64 and aarch64"
#endif
