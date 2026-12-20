// SPDX-License-Identifier: MIT OR Apache-2.0
// LD_PRELOAD counting allocator (glibc): the live heap, exact, no sampling. Prints
// "count-alloc: live_bytes=N live_blocks=M" to stderr at exit. Used by tools/gate/bytes-at-exit.sh
// (release test plan, item 2, "Bytes at exit"). Build: cc -O2 -shared -fPIC count-alloc.c -o count-alloc.so
#define _GNU_SOURCE
#include <malloc.h>
#include <stdio.h>
#include <stddef.h>
#include <stdatomic.h>
#include <string.h>

extern void *__libc_malloc(size_t), *__libc_calloc(size_t, size_t), *__libc_realloc(void *, size_t);
extern void *__libc_memalign(size_t, size_t);
extern void __libc_free(void *);

static atomic_long live, blocks;

// Every block carries a 16-byte header {raw pointer, requested size}, so the live total is the sum of the
// REQUESTED sizes. malloc_usable_size would not do: glibc rounds a chunk up by 16 bytes when the remainder
// is too small to split, so the same program showed 16 bytes more at exactly 130 conversions (issue 425).
struct hdr { void *raw; size_t size; };
static void *mk(void *raw, size_t al, size_t n) {
  if (!raw) return NULL;
  char *u = (char *)raw + al;
  struct hdr *h = (struct hdr *)(u - sizeof *h);
  h->raw = raw; h->size = n;
  atomic_fetch_add(&live, (long)n); atomic_fetch_add(&blocks, 1);
  return u;
}
static struct hdr *hd(void *p) { return (struct hdr *)((char *)p - sizeof(struct hdr)); }

void *malloc(size_t n) { return mk(__libc_malloc(n + 16), 16, n); }
void *calloc(size_t a, size_t b) {
  size_t n;
  if (__builtin_mul_overflow(a, b, &n)) return NULL;
  return mk(__libc_calloc(1, n + 16), 16, n);
}
void *memalign(size_t al, size_t n) {
  if (al < 16) al = 16;
  return mk(__libc_memalign(al, n + al), al, n);
}
void *aligned_alloc(size_t al, size_t n) { return memalign(al, n); }
int posix_memalign(void **out, size_t al, size_t n) {
  void *p = memalign(al, n);
  if (!p) return 12;
  *out = p;
  return 0;
}
void free(void *p) {
  if (!p) return;
  struct hdr *h = hd(p);
  atomic_fetch_sub(&live, (long)h->size); atomic_fetch_sub(&blocks, 1);
  __libc_free(h->raw);
}
void *realloc(void *p, size_t n) {
  if (!p) return malloc(n);
  if (!n) { free(p); return NULL; }
  size_t old = hd(p)->size;
  void *q = malloc(n);
  if (!q) return NULL;
  memcpy(q, p, old < n ? old : n);
  free(p);
  return q;
}
__attribute__((destructor)) static void report(void) {
  fprintf(stderr, "count-alloc: live_bytes=%ld live_blocks=%ld\n", atomic_load(&live), atomic_load(&blocks));
}
