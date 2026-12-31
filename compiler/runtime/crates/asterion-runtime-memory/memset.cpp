// `memset` on the function of LLVM, for which a large piece takes up to three times as long as for musl. LLVM has a
// switch for this where memory is copied, and none here.

#include "src/string/memory_utils/inline_memset.h"

extern "C" void *memset(void *to, int byte, size_t count) {
#if defined(__x86_64__)
  // From here on, the processor fills memory faster on its own.
  constexpr size_t LARGE = 262144;
  if (count >= LARGE) {
    void *place = to;
    asm volatile("rep stosb" : "+D"(place), "+c"(count) : "a"(byte) : "memory");
    return to;
  }
#endif
  LIBC_NAMESPACE::inline_memset(to, static_cast<uint8_t>(byte), count);
  return to;
}
