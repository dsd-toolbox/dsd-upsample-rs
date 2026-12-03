// SPDX-License-Identifier: MIT OR Apache-2.0
// LD_PRELOAD counting allocator (glibc): the live heap, exact, no sampling. Prints
// "count-alloc: live_bytes=N live_blocks=M" to stderr at exit. Used by tools/gate/bytes-at-exit.sh
// (release test plan, item 2, "Bytes at exit"). Build: cc -O2 -shared -fPIC count-alloc.c -o count-alloc.so
#define _GNU_SOURCE
#include <malloc.h>
#include <stdio.h>
#include <stddef.h>
#include <stdatomic.h>

extern void *__libc_malloc(size_t), *__libc_calloc(size_t, size_t), *__libc_realloc(void *, size_t);
extern void *__libc_memalign(size_t, size_t);
extern void __libc_free(void *);

static atomic_long live, blocks;

static void *add(void *p) {
  if (p) { atomic_fetch_add(&live, (long)malloc_usable_size(p)); atomic_fetch_add(&blocks, 1); }
  return p;
}
void *malloc(size_t n) { return add(__libc_malloc(n)); }
void *calloc(size_t a, size_t b) { return add(__libc_calloc(a, b)); }
void *memalign(size_t al, size_t n) { return add(__libc_memalign(al, n)); }
void *aligned_alloc(size_t al, size_t n) { return add(__libc_memalign(al, n)); }
int posix_memalign(void **out, size_t al, size_t n) {
  void *p = add(__libc_memalign(al, n));
  if (!p) return 12;
  *out = p;
  return 0;
}
void free(void *p) {
  if (!p) return;
  atomic_fetch_sub(&live, (long)malloc_usable_size(p)); atomic_fetch_sub(&blocks, 1);
  __libc_free(p);
}
void *realloc(void *p, size_t n) {
  if (!p) return malloc(n);
  if (!n) { free(p); return NULL; }
  long before = (long)malloc_usable_size(p);
  void *q = __libc_realloc(p, n);
  if (q) atomic_fetch_add(&live, (long)malloc_usable_size(q) - before);
  return q;
}
__attribute__((destructor)) static void report(void) {
  fprintf(stderr, "count-alloc: live_bytes=%ld live_blocks=%ld\n", atomic_load(&live), atomic_load(&blocks));
}
