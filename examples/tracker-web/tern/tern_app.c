#define TR_STATIC
#define TR_EXTERN
/* The few C library functions the Tern runtime uses, for WebAssembly, where
 * there is no C library. This text is placed ahead of rt.c in the one C file
 * a `tern build --wasm` compiles.
 *
 * Memory, output, float formatting and a little maths are provided by the
 * host: Rust functions in the generated tern_app.rs. Memory comes from an
 * arena there that is emptied after each call into Tern, so `free` does
 * nothing.
 */
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

typedef int FILE;
#define stdout ((FILE *)1)
#define stderr ((FILE *)2)
#define EOF (-1)

extern void *tr_host_malloc(size_t n);
extern void *tr_host_realloc(void *p, size_t n);
extern void tr_host_write(int32_t fd, const char *p, int32_t n);
extern void tr_host_exit(int32_t code);
/* Writes d as printf would with %.<prec>e (style 'e'), %.<prec>f ('f') or %g ('g'). */
extern int32_t tr_host_fmt(double d, int32_t style, int32_t prec, char *buf, int32_t cap);
/* Parses all n bytes as a number; *ok says whether they were one. */
extern double tr_host_strtod(const char *p, int32_t n, int32_t *ok);
/* 0: pow(a, b)   1: fmod(a, b)   2: round(a)   3-9: sin cos tan atan2 exp ln log10 */
extern double tr_host_math(int32_t op, double a, double b);

/* These four come with the Rust standard library on this target. */
void *memcpy(void *, const void *, size_t);
void *memmove(void *, const void *, size_t);
void *memset(void *, int, size_t);
int memcmp(const void *, const void *, size_t);

static void *malloc(size_t n) { return tr_host_malloc(n); }
static void *realloc(void *p, size_t n) { return tr_host_realloc(p, n); }
static void free(void *p) { (void)p; }
static void *calloc(size_t a, size_t b) {
  void *p = tr_host_malloc(a * b);
  memset(p, 0, a * b);
  return p;
}

static size_t strlen(const char *s) {
  size_t n = 0;
  while (s[n]) n++;
  return n;
}
static void *memchr(const void *s, int c, size_t n) {
  const unsigned char *p = s;
  for (size_t i = 0; i < n; i++)
    if (p[i] == (unsigned char)c) return (void *)(p + i);
  return 0;
}
static char *strchr(const char *s, int c) {
  for (;; s++) {
    if (*s == (char)c) return (char *)s;
    if (!*s) return 0;
  }
}
static char *strpbrk(const char *s, const char *set) {
  for (; *s; s++)
    if (strchr(set, *s)) return (char *)s;
  return 0;
}
static char *strcat(char *d, const char *s) {
  memcpy(d + strlen(d), s, strlen(s) + 1);
  return d;
}
static int atoi(const char *s) {
  int sign = 1, v = 0;
  if (*s == '-' || *s == '+') sign = *s++ == '-' ? -1 : 1;
  while (*s >= '0' && *s <= '9') v = v * 10 + (*s++ - '0');
  return sign * v;
}

static double sqrt(double x) { return __builtin_sqrt(x); }
static double floor(double x) { return __builtin_floor(x); }
static double trunc(double x) { return __builtin_trunc(x); }
static double fabs(double x) { return __builtin_fabs(x); }
static double pow(double a, double b) { return tr_host_math(0, a, b); }
static double fmod(double a, double b) { return tr_host_math(1, a, b); }
static double round(double a) { return tr_host_math(2, a, 0); }
static double ceil(double x) { return __builtin_ceil(x); }
static double sin(double a) { return tr_host_math(3, a, 0); }
static double cos(double a) { return tr_host_math(4, a, 0); }
static double tan(double a) { return tr_host_math(5, a, 0); }
static double atan2(double a, double b) { return tr_host_math(6, a, b); }
static double exp(double a) { return tr_host_math(7, a, 0); }
static double log(double a) { return tr_host_math(8, a, 0); }
static double log10(double a) { return tr_host_math(9, a, 0); }
#define isnan(x) __builtin_isnan(x)
#define isinf(x) __builtin_isinf(x)
#define signbit(x) __builtin_signbit(x)

static double strtod(const char *s, char **end) {
  int32_t ok = 0, n = (int32_t)strlen(s);
  double d = tr_host_strtod(s, n, &ok);
  if (end) *end = (char *)s + (ok ? n : 0);
  return d;
}

/* The conversions the runtime uses, and no others: %s %.*s %d %u %0Nu %lld
 * %.*e %.*f %g %%. */
static int vsnprintf(char *out, size_t cap, const char *fmt, va_list ap) {
  size_t n = 0;
#define TR_PUT(c) do { if (n + 1 < cap) out[n] = (c); n++; } while (0)
  for (; *fmt; fmt++) {
    if (*fmt != '%') {
      TR_PUT(*fmt);
      continue;
    }
    fmt++;
    int zero = 0, width = 0, prec = -1, wide = 0;
    if (*fmt == '0') zero = 1, fmt++;
    while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
    if (*fmt == '.') {
      fmt++;
      if (*fmt == '*') prec = va_arg(ap, int), fmt++;
    }
    while (*fmt == 'l') wide++, fmt++;
    char tmp[400];
    int len = 0;
    switch (*fmt) {
      case '%': TR_PUT('%'); continue;
      case 's': {
        const char *s = va_arg(ap, const char *);
        for (int i = 0; (prec < 0 || i < prec) && s[i]; i++) TR_PUT(s[i]);
        continue;
      }
      case 'd':
      case 'u': {
        int64_t v = wide ? va_arg(ap, long long) : *fmt == 'd' ? (int64_t)va_arg(ap, int) : (int64_t)va_arg(ap, unsigned);
        uint64_t m = v < 0 ? 0 - (uint64_t)v : (uint64_t)v;
        do tmp[len++] = (char)('0' + m % 10); while (m /= 10);
        while (len < width && zero) tmp[len++] = '0';
        if (v < 0) tmp[len++] = '-';
        while (len) TR_PUT(tmp[--len]);
        continue;
      }
      case 'e':
      case 'f':
      case 'g':
        len = tr_host_fmt(va_arg(ap, double), *fmt, prec, tmp, sizeof tmp);
        for (int i = 0; i < len; i++) TR_PUT(tmp[i]);
        continue;
      default: TR_PUT('?'); continue;
    }
  }
#undef TR_PUT
  if (cap) out[n < cap ? n : cap - 1] = 0;
  return (int)n;
}

static int snprintf(char *out, size_t cap, const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  int n = vsnprintf(out, cap, fmt, ap);
  va_end(ap);
  return n;
}
static int sprintf(char *out, const char *fmt, ...) {
  va_list ap;
  va_start(ap, fmt);
  int n = vsnprintf(out, 1 << 20, fmt, ap);
  va_end(ap);
  return n;
}
static int fprintf(FILE *f, const char *fmt, ...) {
  char buf[1024];
  va_list ap;
  va_start(ap, fmt);
  int n = vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  tr_host_write(f == stderr ? 2 : 1, buf, n < (int)sizeof buf ? n : (int)sizeof buf - 1);
  return n;
}
static int printf(const char *fmt, ...) {
  char buf[1024];
  va_list ap;
  va_start(ap, fmt);
  int n = vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  tr_host_write(1, buf, n < (int)sizeof buf ? n : (int)sizeof buf - 1);
  return n;
}
static size_t fwrite(const void *p, size_t size, size_t count, FILE *f) {
  tr_host_write(f == stderr ? 2 : 1, p, (int32_t)(size * count));
  return count;
}
static int putchar(int c) {
  char b = (char)c;
  tr_host_write(1, &b, 1);
  return c;
}
static int puts(const char *s) {
  tr_host_write(1, s, (int32_t)strlen(s));
  return putchar('\n');
}
static int fflush(FILE *f) { (void)f; return 0; }
static int getchar(void) { return EOF; }
static void exit(int code) {
  tr_host_exit(code);
  __builtin_trap();
}

/* The Tern runtime.
 *
 * This one file is the only implementation of every operation that could
 * behave differently between the interpreter and compiled code: division,
 * bounds checks, lists, text, printing, faults. The interpreter calls it
 * through a shared library, development builds link against that same
 * library, and release builds include it directly (TR_STATIC) so the C
 * compiler can inline it.
 *
 * Every value is one 64-bit word: an int, a bool (0 or 1), or a pointer to a
 * text, list or struct. Every runtime function takes and returns words.
 * Memory is freed by the collector below (see "memory").
 */
#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE /* for pthread_getattr_np */
#endif

#ifdef TR_STATIC
/* TR_EXTERN: a linked Rust library calls into the runtime, so its functions
 * must be visible to the linker. */
#ifdef TR_EXTERN
#define API
#else
#define API static
#endif
#else
#define API __attribute__((visibility("default")))
/* Development builds only: the table of compiled functions by definition id
 * (null when a definition is being interpreted) and the way back into the
 * interpreter. */
API void **tr_slots;
API int64_t (*tr_host)(int64_t id, int64_t *argv, int64_t argc);
/* Where execution is (definition id and line, packed), kept current by the
 * interpreter and development code, and a host function that prints it. */
API int64_t tr_at;
API void (*tr_where)(int64_t at);
#endif

typedef struct { int64_t len; char d[]; } tr_text;
typedef struct { int64_t len, cap; int64_t *d; } tr_list;

static int tr_dying_of_fault;
static void tr_die(const char *msg) {
  tr_dying_of_fault = 1;
  fflush(stdout);
  fprintf(stderr, "fault: %s\n", msg);
#ifndef TR_STATIC
  if (tr_where) tr_where(tr_at);
#endif
  exit(2);
}

#ifndef __wasm__
/* Running out of stack arrives as a signal, not as something the program can
 * test for. Without this the process would die with whatever it had printed
 * still unwritten and no word of explanation. The handler runs on its own
 * small stack, since the usual one is the thing that is full. */
static void tr_crashed(int sig) {
  static const char msg[] = "fault: recursion is too deep: the stack is full (or the program crashed)\n";
  (void)sig;
  fflush(stdout);
  if (write(2, msg, sizeof msg - 1)) {}
  _exit(2);
}
__attribute__((constructor)) static void tr_watch_stack(void) {
  static char alt[1 << 16];
  stack_t ss;
  ss.ss_sp = alt;
  ss.ss_size = sizeof alt;
  ss.ss_flags = 0;
  sigaltstack(&ss, 0);
  struct sigaction sa;
  memset(&sa, 0, sizeof sa);
  sa.sa_handler = tr_crashed;
  sa.sa_flags = SA_ONSTACK;
  sigaction(SIGSEGV, &sa, 0);
  sigaction(SIGBUS, &sa, 0);
}
#endif

/* ---- memory ----
 *
 * Every block counts the references to it, and is freed when the last one
 * goes. A value is an untagged word, so the runtime cannot tell a reference
 * from a number by looking: each block records which of its words are
 * references, and that is set by whoever makes it, from the types.
 *
 * The rule everywhere, in this file, in compiled code and in the
 * interpreter: a function borrows its arguments and owns what it returns.
 * Borrowing leaves the count alone; a list, map or other block that keeps a
 * value takes a reference of its own (tr_retain). Whoever owns a reference
 * gives it up with tr_drop.
 *
 * TERN_RC_CHECK=1 never reuses a freed block and stops the program if one is
 * touched again. TERN_RC_STATS=1 reports at exit how many blocks were made
 * and how many were never freed.
 */
enum { TR_RAW = 0, TR_REC = 1, TR_LIST = 2, TR_MAP = 3, TR_DEAD = 0xff };
typedef struct {
  uint32_t rc;    /* TR_FOREVER: not counted and never freed */
  uint8_t kind;
  uint8_t refs;   /* a list: 1 if its items are references. a map: 1 keys, 2 values */
  uint16_t words; /* TR_REC: how many words */
  uint64_t mask;  /* TR_REC: bit i is set if word i is a reference. TR_RAW: its size */
} tr_head;
#define TR_HEAD ((size_t)16)
#define TR_FOREVER UINT32_MAX
#define TR_H(w) ((tr_head *)((char *)(w) - TR_HEAD))
/* Which references a list or map holds (tr_head.refs). */
#define TR_ITEMS 1
#define TR_KEYS 1
#define TR_VALUES 2

static size_t tr_made, tr_freed, tr_forevers;
static int tr_mem_ready, tr_check;

static void tr_mem_report(void) {
  /* A program stopped by a fault frees nothing on its way out. */
  if (tr_dying_of_fault) return;
  fprintf(stderr, "[rc] %zu blocks made, %zu never freed\n", tr_made, tr_made - tr_freed - tr_forevers);
}

static void tr_mem_init(void) {
  tr_mem_ready = 1;
#ifndef __wasm__
  if (getenv("TERN_RC_CHECK")) tr_check = 1;
  if (getenv("TERN_RC_STATS")) atexit(tr_mem_report);
#endif
}

static void tr_misused(void) { tr_die("internal error: a value was used after it was freed"); }
#define TR_USE(w) do { if (tr_check && TR_H(w)->kind == TR_DEAD) tr_misused(); } while (0)

/* Small blocks that have been freed are kept, by size, and handed out again:
 * most allocations are small and short-lived. (Not in a page, where the
 * memory under these lists is emptied after each call.) */
#define TR_CLASSES 64
static void *tr_spare[TR_CLASSES];
static size_t tr_class(size_t n) { return (TR_HEAD + n + 15) / 16; }

static void *tr_new(size_t n, int kind, int zero) {
  if (!tr_mem_ready) tr_mem_init();
  size_t c = tr_class(n);
  tr_head *h;
#ifndef __wasm__
  if (c < TR_CLASSES && tr_spare[c]) {
    h = tr_spare[c];
    tr_spare[c] = *(void **)h;
    if (zero) memset((char *)h + TR_HEAD, 0, c * 16 - TR_HEAD);
  } else
#endif
  {
    size_t bytes = c < TR_CLASSES ? c * 16 : TR_HEAD + n;
    h = zero ? calloc(1, bytes) : malloc(bytes);
    if (!h) tr_die("out of memory");
  }
  h->rc = 1;
  h->kind = (uint8_t)kind;
  h->refs = 0;
  h->words = 0;
  h->mask = n;
  tr_made++;
  return (char *)h + TR_HEAD;
}

/* The payload size a block was made with. */
static size_t tr_size(const tr_head *h) {
  if (h->kind == TR_REC) return (size_t)h->words * 8;
  return h->mask;
}

/* Gives a block's memory back. What it refers to is the caller's business. */
static void tr_free_block(void *p) {
  tr_head *h = TR_H(p);
  size_t n = tr_size(h), c = tr_class(n);
  tr_freed++;
  if (tr_check) {
    memset(p, 0xdd, n);
    h->kind = TR_DEAD;
    h->rc = 0;
    return;
  }
#ifdef __wasm__
  (void)c;
#else
  if (c < TR_CLASSES) {
    *(void **)h = tr_spare[c];
    tr_spare[c] = h;
  } else {
    free(h);
  }
#endif
}

/* Working memory of the runtime's own: one owner, no count, no references. */
static void *tr_mem(size_t n) { return tr_new(n, TR_RAW, 1); }
static void *tr_mem_bytes(size_t n) { return tr_new(n, TR_RAW, 0); }
static void *tr_grow(void *p, size_t n) {
  size_t old = tr_size(TR_H(p));
  void *q = tr_new(n, TR_RAW, 1);
  memcpy(q, p, old < n ? old : n);
  tr_free_block(p);
  return q;
}

static void tr_dead(int64_t w);

API int64_t tr_retain(int64_t w) {
  if (w) {
    tr_head *h = TR_H(w);
    if (h->rc != TR_FOREVER) {
      if (tr_check && h->kind == TR_DEAD) tr_misused();
      h->rc++;
    }
  }
  return w;
}

API int64_t tr_drop(int64_t w) {
  if (w) {
    tr_head *h = TR_H(w);
    if (h->rc != TR_FOREVER) {
      if (tr_check && h->kind == TR_DEAD) tr_misused();
      if (--h->rc == 0) tr_dead(w);
    }
  }
  return 0;
}

/* For a value whose type a function with type parameters does not know:
 * `counted` says, at run time, whether it is a block. */
API int64_t tr_retain_if(int64_t w, int64_t counted) { return counted ? tr_retain(w) : w; }
API int64_t tr_drop_if(int64_t w, int64_t counted) { return counted ? tr_drop(w) : 0; }

/* Keeps a block for the life of the program: the text of a literal, which
 * the interpreter makes once and its syntax tree holds. */
API int64_t tr_forever(int64_t w) {
  TR_H(w)->rc = TR_FOREVER;
  tr_forevers++;
  return w;
}

/* A block of words, with a bit set in the mask for each that is a reference. */
API int64_t tr_alloc(int64_t words, int64_t mask) {
  void *p = tr_new((size_t)words * 8, TR_REC, 1);
  tr_head *h = TR_H(p);
  h->words = (uint16_t)words;
  h->mask = (uint64_t)mask;
  return (int64_t)p;
}

#ifdef TR_STATIC
/* A release build keeps a result, and a value of an enum whose variants have
 * at most one field, out of the heap while it is in a local, a parameter or
 * a function's result. These are those forms. Each owns what a block of the
 * same value would: `keep` takes a reference of the holder's own, `free`
 * gives it up, `box` hands the value over as a block, and `un` takes a block
 * over and gives the value.
 *
 * tr_res: `e` is 0 for ok, and `v` is the value or the error's message.
 * `ok` says whether the value is counted; a message always is.
 * tr_en: the variant, its field, and the block this was read from if any:
 * while it has one, that is what it owns, and storing it again makes no new
 * block. `refs` has a bit for each variant whose field is counted, `unit`
 * for each with no field, which is one shared block.
 * tr_res2: a result of such an enum; an error's message is in `v.v`. */
typedef struct { int64_t e, v; } tr_res;
typedef struct { int64_t e, v, w; } tr_en;
typedef struct { int64_t e; tr_en v; } tr_res2;
static const struct { tr_head h; int64_t w[2]; } tr_unit[64] = { { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 0, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 1, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 2, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 3, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 4, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 5, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 6, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 7, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 8, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 9, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 10, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 11, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 12, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 13, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 14, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 15, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 16, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 17, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 18, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 19, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 20, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 21, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 22, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 23, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 24, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 25, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 26, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 27, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 28, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 29, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 30, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 31, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 32, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 33, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 34, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 35, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 36, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 37, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 38, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 39, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 40, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 41, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 42, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 43, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 44, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 45, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 46, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 47, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 48, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 49, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 50, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 51, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 52, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 53, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 54, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 55, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 56, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 57, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 58, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 59, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 60, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 61, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 62, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 63, 0 } } };

static inline tr_res tr_res_keep(tr_res r, int ok) {
  if (r.e || ok) tr_retain(r.v);
  return r;
}
static inline void tr_res_free(tr_res r, int ok) {
  if (r.e || ok) tr_drop(r.v);
}
static inline int64_t tr_res_box(tr_res r, int ok) {
  int64_t *p = (int64_t *)tr_alloc(2, r.e || ok ? 2 : 0);
  p[0] = r.e;
  p[1] = r.v;
  return (int64_t)p;
}
static inline tr_res tr_res_un(int64_t w, int ok) {
  int64_t *p = (int64_t *)w;
  tr_res r = { p[0], p[1] };
  if (r.e || ok) tr_retain(r.v);
  tr_drop(w);
  return r;
}
static inline tr_en tr_en_keep(tr_en x, uint64_t refs) {
  if (x.w) tr_retain(x.w);
  else if ((refs >> x.e) & 1) tr_retain(x.v);
  return x;
}
static inline void tr_en_free(tr_en x, uint64_t refs) {
  if (x.w) tr_drop(x.w);
  else if ((refs >> x.e) & 1) tr_drop(x.v);
}
static inline int64_t tr_en_box(tr_en x, uint64_t unit, uint64_t refs) {
  if (x.w) return x.w;
  if ((unit >> x.e) & 1) return (int64_t)tr_unit[x.e].w;
  int64_t *p = (int64_t *)tr_alloc(2, (refs >> x.e) & 1 ? 2 : 0);
  p[0] = x.e;
  p[1] = x.v;
  return (int64_t)p;
}
static inline tr_en tr_en_un(int64_t w) {
  int64_t *p = (int64_t *)w;
  return (tr_en){ p[0], p[1], w };
}
static inline tr_res2 tr_res2_keep(tr_res2 r, uint64_t refs) {
  if (r.e) tr_retain(r.v.v);
  else tr_en_keep(r.v, refs);
  return r;
}
static inline void tr_res2_free(tr_res2 r, uint64_t refs) {
  if (r.e) tr_drop(r.v.v);
  else tr_en_free(r.v, refs);
}
static inline int64_t tr_res2_box(tr_res2 r, uint64_t unit, uint64_t refs) {
  int64_t inner = r.e ? r.v.v : tr_en_box(r.v, unit, refs);
  int64_t *p = (int64_t *)tr_alloc(2, 2);
  p[0] = r.e;
  p[1] = inner;
  return (int64_t)p;
}
static inline tr_res2 tr_res2_un(int64_t w) {
  int64_t *p = (int64_t *)w;
  tr_res2 r;
  if (p[0]) r = (tr_res2){ p[0], { 0, tr_retain(p[1]), 0 } };
  else r = (tr_res2){ 0, tr_en_un(tr_retain(p[1])) };
  tr_drop(w);
  return r;
}
#endif

typedef struct { int64_t key, val; uint64_t hash; int64_t live; } tr_ent;
typedef struct {
  int64_t text;   /* keys are text (1) or int (0) */
  int64_t len;    /* live entries */
  int64_t used;   /* entries in e, live or removed */
  int64_t cap;
  tr_ent *e;
  int64_t slots;  /* size of idx, a power of two */
  int64_t *idx;   /* 0 = empty, else entry position + 1 */
} tr_map;

/* Frees one block whose count has reached zero, dropping what it refers to.
 * Those may reach zero in turn. Past a depth of 64 they wait on a list
 * instead, so that freeing a long chain does not recurse a long way. */
static int64_t *tr_dying;
static size_t tr_ndying, tr_cap_dying;
static int tr_burying;

static void tr_bury(int64_t w) {
  tr_head *h = TR_H(w);
  if (h->kind == TR_REC) {
    int64_t *p = (int64_t *)w;
    uint64_t m = h->mask;
    for (int i = 0; m; i++, m >>= 1)
      if (m & 1) tr_drop(p[i]);
  } else if (h->kind == TR_LIST) {
    tr_list *l = (tr_list *)w;
    if (h->refs)
      for (int64_t i = 0; i < l->len; i++) tr_drop(l->d[i]);
    if (l->d != (int64_t *)(l + 1)) tr_free_block(l->d);
  } else if (h->kind == TR_MAP) {
    tr_map *m = (tr_map *)w;
    if (h->refs)
      for (int64_t i = 0; i < m->used; i++)
        if (m->e[i].live) {
          if (h->refs & TR_KEYS) tr_drop(m->e[i].key);
          if (h->refs & TR_VALUES) tr_drop(m->e[i].val);
        }
    if (m->e != (tr_ent *)(m + 1)) tr_free_block(m->e);
    if (m->idx) tr_free_block(m->idx);
  }
  tr_free_block((void *)w);
}

static void tr_dead(int64_t w) {
  tr_head *h = TR_H(w);
  /* Most of what dies refers to nothing else. */
  if (h->kind == TR_RAW || (h->kind == TR_REC && h->mask == 0)) {
    tr_free_block((void *)w);
    return;
  }
  if (tr_burying < 64) {
    tr_burying++;
    tr_bury(w);
    tr_burying--;
    while (tr_burying == 0 && tr_ndying) {
      tr_burying++;
      tr_bury(tr_dying[--tr_ndying]);
      tr_burying--;
    }
    return;
  }
  if (tr_ndying == tr_cap_dying) {
    tr_cap_dying = tr_cap_dying ? tr_cap_dying * 2 : 256;
    tr_dying = realloc(tr_dying, tr_cap_dying * sizeof *tr_dying);
    if (!tr_dying) tr_die("out of memory");
  }
  tr_dying[tr_ndying++] = w;
}

/* Says which references a newly made list or map holds, for one made by a
 * function that could not know. A list takes a reference to each item it
 * already has. Does nothing to one that already knows. */
API int64_t tr_refs(int64_t w, int64_t refs) {
  tr_head *h = TR_H(w);
  if (h->kind == TR_LIST) {
    if ((refs & TR_ITEMS) && !h->refs) {
      tr_list *l = (tr_list *)w;
      h->refs = TR_ITEMS;
      for (int64_t i = 0; i < l->len; i++) tr_retain(l->d[i]);
    }
  } else if (h->kind == TR_MAP) {
    h->refs |= (uint8_t)refs;
  }
  return w;
}

/* ---- contexts ----
 *
 * A context is a value that code reads without being passed it. `with`
 * gives it a value for as long as its block runs: tr_ctx_push on the way in,
 * tr_ctx_pop on every way out. Outside any `with` a context has no value and
 * reads as its default, which the reader supplies.
 */
typedef struct { int64_t set, v, ref, lent; } tr_ctx;
typedef struct { int64_t id, set, v, ref; } tr_saved;
/* One cell per context, made when first set and never moved: a context that
 * code may change is reached by the address of its value. */
static tr_ctx **tr_ctxs;
static size_t tr_nctxs;
static tr_saved *tr_ctx_stack;
static size_t tr_nsaved, tr_cap_saved;

/* A context that a call is changing through a `mut` parameter is lent to
 * that call, and until it returns cannot be reached by its name: the
 * parameter is the one way to it. (The callee could otherwise replace or
 * free, by name, the very thing its parameter points into.) */
static void tr_ctx_is_lent(void) {
  tr_die("a context was used by its name while a call was changing it through a `mut` parameter: inside that call, use the parameter; or give the call a copy and store the result back afterwards");
}

API int64_t tr_ctx_get(int64_t id, int64_t fallback) {
  if ((size_t)id >= tr_nctxs || !tr_ctxs[id]) return fallback;
  if (tr_ctxs[id]->lent) tr_ctx_is_lent();
  return tr_ctxs[id]->set ? tr_ctxs[id]->v : fallback;
}

API int64_t tr_ctx_lend(int64_t id) {
  if ((size_t)id < tr_nctxs && tr_ctxs[id]) tr_ctxs[id]->lent++;
  return 0;
}
API int64_t tr_ctx_unlend(int64_t id) {
  if ((size_t)id < tr_nctxs && tr_ctxs[id]) tr_ctxs[id]->lent--;
  return 0;
}

/* The address of a context's value, for code that changes it. Only `with`
 * gives a context a value to change. */
API int64_t tr_ctx_slot(int64_t id) {
  if ((size_t)id >= tr_nctxs || !tr_ctxs[id] || !tr_ctxs[id]->set)
    tr_die("a context was changed where it has no value: only inside a `with` that sets it can it be changed");
  if (tr_ctxs[id]->lent) tr_ctx_is_lent();
  return (int64_t)&tr_ctxs[id]->v;
}

/* Takes over the caller's reference to v, if v is one (`ref`). */
API int64_t tr_ctx_push(int64_t id, int64_t v, int64_t ref) {
  if ((size_t)id >= tr_nctxs) {
    size_t n = (size_t)id + 16;
    tr_ctx **grown = malloc(n * sizeof *grown);
    if (!grown) tr_die("out of memory");
    memset(grown, 0, n * sizeof *grown);
    if (tr_nctxs) memcpy(grown, tr_ctxs, tr_nctxs * sizeof *grown);
    tr_ctxs = grown; /* the old table is small and is left to the arena or the OS */
    tr_nctxs = n;
  }
  if (!tr_ctxs[id]) {
    tr_ctxs[id] = malloc(sizeof(tr_ctx));
    if (!tr_ctxs[id]) tr_die("out of memory");
    memset(tr_ctxs[id], 0, sizeof(tr_ctx));
  }
  if (tr_nsaved == tr_cap_saved) {
    size_t n = tr_cap_saved ? tr_cap_saved * 2 : 64;
    tr_saved *grown = malloc(n * sizeof *grown);
    if (!grown) tr_die("out of memory");
    if (tr_nsaved) memcpy(grown, tr_ctx_stack, tr_nsaved * sizeof *grown);
    tr_ctx_stack = grown;
    tr_cap_saved = n;
  }
  tr_saved *s = &tr_ctx_stack[tr_nsaved++];
  tr_ctx *c = tr_ctxs[id];
  if (c->lent) tr_ctx_is_lent();
  s->id = id;
  s->set = c->set;
  s->v = c->v;
  s->ref = c->ref;
  c->set = 1;
  c->v = v;
  c->ref = ref;
  return 0;
}

API int64_t tr_ctx_pop(void) {
  tr_saved *s = &tr_ctx_stack[--tr_nsaved];
  tr_ctx *c = tr_ctxs[s->id];
  if (c->ref) tr_drop(c->v);
  c->set = s->set;
  c->v = s->v;
  c->ref = s->ref;
  return 0;
}

/* Forgets every `with`. In a page, a call that faulted never ran its pops,
 * and the memory these tables were in has been taken back. */
API int64_t tr_ctx_reset(void) {
  tr_ctxs = 0;
  tr_ctx_stack = 0;
  tr_nctxs = tr_nsaved = tr_cap_saved = 0;
  return 0;
}

API int64_t tr_div(int64_t a, int64_t b) {
  if (b == 0) tr_die("division by zero");
  if (b == -1) return (int64_t)(0 - (uint64_t)a);
  return a / b;
}

API int64_t tr_mod(int64_t a, int64_t b) {
  if (b == 0) tr_die("remainder by zero");
  if (b == -1) return 0;
  return a % b;
}

/* A list's items start out in the list's own block, when there is room for
 * them there, and move to a block of their own when it grows past that. */
#define TR_LIST_ROOM 16
static int64_t *tr_list_own(tr_list *l) { return (int64_t *)(l + 1); }

API int64_t tr_list_new(int64_t cap) {
  if (cap < 4) cap = 4;
  tr_list *l;
  if (cap <= TR_LIST_ROOM) {
    l = tr_new(sizeof(tr_list) + (size_t)cap * 8, TR_LIST, 0);
    l->d = tr_list_own(l);
  } else {
    l = tr_new(sizeof(tr_list), TR_LIST, 0);
    l->d = tr_mem((size_t)cap * 8);
  }
  l->len = 0;
  l->cap = cap;
  return (int64_t)l;
}

/* A new list that will hold references. */
static int64_t tr_ref_list(int64_t cap) {
  int64_t l = tr_list_new(cap);
  TR_H(l)->refs = TR_ITEMS;
  return l;
}

API int64_t tr_list_len(int64_t l) {
  TR_USE(l);
  return ((tr_list *)l)->len;
}

static void tr_range(int64_t i, int64_t len) {
  char buf[96];
  snprintf(buf, sizeof buf, "list index %lld is out of range (length %lld)", (long long)i, (long long)len);
  tr_die(buf);
}

API int64_t tr_list_get(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return TR_H(lw)->refs ? tr_retain(l->d[i]) : l->d[i];
}

API int64_t tr_list_set(int64_t lw, int64_t i, int64_t v) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  int64_t old = l->d[i];
  l->d[i] = v;
  if (TR_H(lw)->refs) {
    tr_retain(v);
    tr_drop(old);
  }
  return 0;
}

/* Adds a value, taking over the caller's reference if it is one. */
API int64_t tr_push_own(int64_t lw, int64_t v) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if (l->len == l->cap) {
    l->cap *= 2;
    if (l->d == tr_list_own(l)) {
      int64_t *d = tr_mem_bytes((size_t)l->cap * 8);
      memcpy(d, l->d, (size_t)l->len * 8);
      l->d = d;
    } else {
      l->d = tr_grow(l->d, (size_t)l->cap * 8);
    }
  }
  l->d[l->len++] = v;
  return 0;
}

API int64_t tr_push(int64_t lw, int64_t v) {
  if (TR_H(lw)->refs) tr_retain(v);
  return tr_push_own(lw, v);
}

API int64_t tr_pop(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  if (l->len == 0) tr_die("pop from an empty list");
  return l->d[--l->len];
}

API int64_t tr_text_new(int64_t bytes, int64_t len) {
  tr_text *t = tr_mem_bytes(sizeof(tr_text) + (size_t)len);
  t->len = len;
  memcpy(t->d, (const char *)bytes, (size_t)len);
  return (int64_t)t;
}

API int64_t tr_text_len(int64_t t) { return ((tr_text *)t)->len; }

API int64_t tr_text_concat(int64_t aw, int64_t bw) {
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  tr_text *t = tr_mem_bytes(sizeof(tr_text) + (size_t)(a->len + b->len));
  t->len = a->len + b->len;
  memcpy(t->d, a->d, (size_t)a->len);
  memcpy(t->d + a->len, b->d, (size_t)b->len);
  return (int64_t)t;
}

API int64_t tr_text_eq(int64_t aw, int64_t bw) {
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  return a->len == b->len && memcmp(a->d, b->d, (size_t)a->len) == 0;
}

API int64_t tr_substr(int64_t tw, int64_t from, int64_t to) {
  tr_text *t = (tr_text *)tw;
  if (from < 0 || to < from || to > t->len) {
    char buf[112];
    snprintf(buf, sizeof buf, "substr range %lld..%lld is out of range (length %lld)", (long long)from,
             (long long)to, (long long)t->len);
    tr_die(buf);
  }
  return tr_text_new((int64_t)(t->d + from), to - from);
}

API int64_t tr_ord(int64_t tw, int64_t i) {
  tr_text *t = (tr_text *)tw;
  if ((uint64_t)i >= (uint64_t)t->len) {
    char buf[96];
    snprintf(buf, sizeof buf, "text index %lld is out of range (length %lld)", (long long)i, (long long)t->len);
    tr_die(buf);
  }
  return (unsigned char)t->d[i];
}

API int64_t tr_chr(int64_t c) {
  if (c < 0 || c > 255) tr_die("chr needs a value from 0 to 255");
  char b = (char)c;
  return tr_text_new((int64_t)&b, 1);
}

API int64_t tr_int_to_text(int64_t n) {
  char buf[32], *p = buf + sizeof buf;
  uint64_t m = n < 0 ? 0 - (uint64_t)n : (uint64_t)n;
  do {
    *--p = (char)('0' + m % 10);
    m /= 10;
  } while (m);
  if (n < 0) *--p = '-';
  return tr_text_new((int64_t)p, buf + sizeof buf - p);
}

API int64_t tr_bool_to_text(int64_t b) { return b ? tr_text_new((int64_t)"true", 4) : tr_text_new((int64_t)"false", 5); }

API int64_t tr_parse_int(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t i = 0, neg = 0;
  uint64_t v = 0;
  if (i < t->len && (t->d[i] == '-' || t->d[i] == '+')) neg = t->d[i++] == '-';
  if (i == t->len) tr_die("parse_int: not a number");
  for (; i < t->len; i++) {
    if (t->d[i] < '0' || t->d[i] > '9') tr_die("parse_int: not a number");
    if (v > (UINT64_MAX - 9) / 10) tr_die("parse_int: number does not fit in 64 bits");
    v = v * 10 + (uint64_t)(t->d[i] - '0');
  }
  if (v > (uint64_t)INT64_MAX + (uint64_t)neg) tr_die("parse_int: number does not fit in 64 bits");
  return neg ? (int64_t)(0 - v) : (int64_t)v;
}

API int64_t tr_print_int(int64_t n) {
  printf("%lld\n", (long long)n);
  return 0;
}

API int64_t tr_print_text(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  fwrite(t->d, 1, (size_t)t->len, stdout);
  putchar('\n');
  return 0;
}

API int64_t tr_print_bool(int64_t b) {
  puts(b ? "true" : "false");
  return 0;
}

/* One byte of input. Not `getchar` where there is better: it takes a lock
 * for every byte. (A page has only `getchar`.) */
#ifdef __wasm__
#define TR_GETC() getchar()
#else
#define TR_GETC() getc_unlocked(stdin)
#endif

/* All lines of standard input, without line ends. */
API int64_t tr_input(void) {
  int64_t out = tr_ref_list(16);
  size_t cap = 256, len = 0;
  char *buf = tr_mem_bytes(cap);
  int c;
  while ((c = TR_GETC()) != EOF) {
    if (c == '\n') {
      if (len && buf[len - 1] == '\r') len--;
      tr_push_own(out, tr_text_new((int64_t)buf, (int64_t)len));
      len = 0;
      continue;
    }
    if (len == cap) {
      cap *= 2;
      buf = tr_grow(buf, cap);
    }
    buf[len++] = (char)c;
  }
  if (len) tr_push_own(out, tr_text_new((int64_t)buf, (int64_t)len));
  tr_free_block(buf);
  return out;
}

API int64_t tr_fault(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  char *msg = tr_mem_bytes((size_t)t->len + 1);
  memcpy(msg, t->d, (size_t)t->len);
  msg[t->len] = 0;
  tr_die(msg);
  return 0;
}

/* ---- text ---- */

API int64_t tr_text_cmp(int64_t aw, int64_t bw) {
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  int64_t n = a->len < b->len ? a->len : b->len;
  int c = memcmp(a->d, b->d, (size_t)n);
  if (c != 0) return c < 0 ? -1 : 1;
  return a->len < b->len ? -1 : a->len > b->len;
}

API int64_t tr_split(int64_t tw, int64_t sw) {
  tr_text *t = (tr_text *)tw, *s = (tr_text *)sw;
  if (s->len == 0) tr_die("split: the separator is empty");
  int64_t out = tr_ref_list(8), start = 0, i = 0;
  while (i + s->len <= t->len) {
    if (memcmp(t->d + i, s->d, (size_t)s->len) == 0) {
      tr_push_own(out, tr_text_new((int64_t)(t->d + start), i - start));
      i += s->len;
      start = i;
    } else {
      i++;
    }
  }
  tr_push_own(out, tr_text_new((int64_t)(t->d + start), t->len - start));
  return out;
}

static int tr_blank(char c) { return c == ' ' || c == '\t' || c == '\r' || c == '\n'; }

API int64_t tr_fields(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t out = tr_ref_list(8), i = 0;
  while (i < t->len) {
    while (i < t->len && tr_blank(t->d[i])) i++;
    int64_t start = i;
    while (i < t->len && !tr_blank(t->d[i])) i++;
    if (i > start) tr_push_own(out, tr_text_new((int64_t)(t->d + start), i - start));
  }
  return out;
}

API int64_t tr_trim(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t a = 0, b = t->len;
  while (a < b && tr_blank(t->d[a])) a++;
  while (b > a && tr_blank(t->d[b - 1])) b--;
  return tr_text_new((int64_t)(t->d + a), b - a);
}

API int64_t tr_trim_left(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t a = 0;
  while (a < t->len && tr_blank(t->d[a])) a++;
  return tr_text_new((int64_t)(t->d + a), t->len - a);
}

API int64_t tr_trim_right(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t b = t->len;
  while (b > 0 && tr_blank(t->d[b - 1])) b--;
  return tr_text_new((int64_t)t->d, b);
}

API int64_t tr_join(int64_t lw, int64_t sw) {
  tr_list *l = (tr_list *)lw;
  tr_text *s = (tr_text *)sw;
  int64_t total = 0;
  for (int64_t i = 0; i < l->len; i++) total += ((tr_text *)l->d[i])->len + (i ? s->len : 0);
  tr_text *t = tr_mem_bytes(sizeof(tr_text) + (size_t)total);
  t->len = total;
  char *p = t->d;
  for (int64_t i = 0; i < l->len; i++) {
    tr_text *x = (tr_text *)l->d[i];
    if (i) { memcpy(p, s->d, (size_t)s->len); p += s->len; }
    memcpy(p, x->d, (size_t)x->len);
    p += x->len;
  }
  return (int64_t)t;
}

API int64_t tr_find(int64_t tw, int64_t sw) {
  tr_text *t = (tr_text *)tw, *s = (tr_text *)sw;
  for (int64_t i = 0; i + s->len <= t->len; i++)
    if (memcmp(t->d + i, s->d, (size_t)s->len) == 0) return i;
  return -1;
}

static int64_t tr_recase(int64_t tw, int upper) {
  tr_text *t = (tr_text *)tw;
  tr_text *o = (tr_text *)tr_text_new((int64_t)t->d, t->len);
  for (int64_t i = 0; i < o->len; i++) {
    char c = o->d[i];
    if (upper && c >= 'a' && c <= 'z') o->d[i] = (char)(c - 32);
    if (!upper && c >= 'A' && c <= 'Z') o->d[i] = (char)(c + 32);
  }
  return (int64_t)o;
}
API int64_t tr_lower(int64_t t) { return tr_recase(t, 0); }
API int64_t tr_upper(int64_t t) { return tr_recase(t, 1); }

/* Whether parse_int would accept the text. */
API int64_t tr_is_int(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t i = 0, neg = 0;
  uint64_t v = 0;
  if (i < t->len && (t->d[i] == '-' || t->d[i] == '+')) neg = t->d[i++] == '-';
  if (i == t->len) return 0;
  for (; i < t->len; i++) {
    if (t->d[i] < '0' || t->d[i] > '9') return 0;
    if (v > (UINT64_MAX - 9) / 10) return 0;
    v = v * 10 + (uint64_t)(t->d[i] - '0');
  }
  return v <= (uint64_t)INT64_MAX + (uint64_t)neg;
}

/* ---- ints ---- */

API int64_t tr_min(int64_t a, int64_t b) { return a < b ? a : b; }
API int64_t tr_max(int64_t a, int64_t b) { return a > b ? a : b; }
API int64_t tr_abs(int64_t a) { return a < 0 ? (int64_t)(0 - (uint64_t)a) : a; }

/* ---- lists ---- */

API int64_t tr_insert(int64_t lw, int64_t i, int64_t v) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i > (uint64_t)l->len) tr_range(i, l->len);
  tr_push_own(lw, 0);
  memmove(l->d + i + 1, l->d + i, (size_t)(l->len - 1 - i) * 8);
  l->d[i] = TR_H(lw)->refs ? tr_retain(v) : v;
  return 0;
}

API int64_t tr_remove_at(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  int64_t v = l->d[i];
  memmove(l->d + i, l->d + i + 1, (size_t)(l->len - 1 - i) * 8);
  l->len--;
  return v;
}

API int64_t tr_repeat(int64_t v, int64_t n) {
  if (n < 0) tr_die("repeat: the count is negative");
  int64_t out = tr_list_new(n);
  tr_list *l = (tr_list *)out;
  for (int64_t i = 0; i < n; i++) l->d[i] = v;
  l->len = n;
  return out;
}

API int64_t tr_reverse(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  for (int64_t a = 0, b = l->len - 1; a < b; a++, b--) {
    int64_t t = l->d[a];
    l->d[a] = l->d[b];
    l->d[b] = t;
  }
  return 0;
}

API int64_t tr_slice(int64_t lw, int64_t from, int64_t to) {
  tr_list *l = (tr_list *)lw;
  if (from < 0 || to < from || to > l->len) {
    char buf[112];
    snprintf(buf, sizeof buf, "slice range %lld..%lld is out of range (length %lld)", (long long)from,
             (long long)to, (long long)l->len);
    tr_die(buf);
  }
  int64_t out = tr_list_new(to - from);
  tr_list *o = (tr_list *)out;
  memcpy(o->d, l->d + from, (size_t)(to - from) * 8);
  o->len = to - from;
  if (TR_H(lw)->refs) tr_refs(out, TR_ITEMS);
  return out;
}

/* Stable merge sort of positions by the values they refer to. */
static int tr_before(int64_t a, int64_t b, int text) { return text ? tr_text_cmp(a, b) < 0 : a < b; }

static void tr_msort(int64_t *idx, int64_t *tmp, int64_t n, const int64_t *vals, int text) {
  if (n < 2) return;
  int64_t h = n / 2;
  tr_msort(idx, tmp, h, vals, text);
  tr_msort(idx + h, tmp, n - h, vals, text);
  int64_t a = 0, b = h, k = 0;
  while (a < h && b < n) tmp[k++] = tr_before(vals[idx[b]], vals[idx[a]], text) ? idx[b++] : idx[a++];
  while (a < h) tmp[k++] = idx[a++];
  while (b < n) tmp[k++] = idx[b++];
  memcpy(idx, tmp, (size_t)n * 8);
}

static int64_t tr_order(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw;
  int64_t out = tr_list_new(l->len);
  tr_list *o = (tr_list *)out;
  int64_t *tmp = tr_mem_bytes((size_t)l->len * 8);
  for (int64_t i = 0; i < l->len; i++) o->d[i] = i;
  o->len = l->len;
  tr_msort(o->d, tmp, l->len, l->d, text);
  tr_free_block(tmp);
  return out;
}
API int64_t tr_order_ints(int64_t l) { return tr_order(l, 0); }
API int64_t tr_order_texts(int64_t l) { return tr_order(l, 1); }

static int64_t tr_sort(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw, *o = (tr_list *)tr_order(lw, text);
  for (int64_t i = 0; i < l->len; i++) o->d[i] = l->d[o->d[i]];
  memcpy(l->d, o->d, (size_t)l->len * 8);
  tr_drop((int64_t)o);
  return 0;
}
API int64_t tr_sort_ints(int64_t l) { return tr_sort(l, 0); }
API int64_t tr_sort_texts(int64_t l) { return tr_sort(l, 1); }

/* ---- maps: hash table that remembers insertion order ---- */

#define TR_MAP_ROOM 8
API int64_t tr_map_new(int64_t text) {
  /* The first entries are in the map's own block and are found by looking
   * through them, which for so few is quicker than a table. The table and a
   * block for the entries are made when it grows past them. */
  tr_map *m = tr_new(sizeof(tr_map) + TR_MAP_ROOM * sizeof(tr_ent), TR_MAP, 0);
  TR_H(m)->refs = text ? TR_KEYS : 0;
  m->text = text;
  m->len = m->used = 0;
  m->cap = TR_MAP_ROOM;
  m->e = (tr_ent *)(m + 1);
  m->slots = 0;
  m->idx = 0;
  return (int64_t)m;
}

static uint64_t tr_hash(const tr_map *m, int64_t k) {
  if (!m->text) {
    uint64_t x = (uint64_t)k + 0x9e3779b97f4a7c15ull;
    x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ull;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebull;
    return x ^ (x >> 31);
  }
  const tr_text *t = (const tr_text *)k;
  uint64_t h = 0xcbf29ce484222325ull;
  for (int64_t i = 0; i < t->len; i++) h = (h ^ (unsigned char)t->d[i]) * 0x100000001b3ull;
  return h;
}

/* Position of the live entry for k, or -1. */
static int64_t tr_map_find(const tr_map *m, int64_t k, uint64_t h) {
  if (!m->idx) {
    for (int64_t i = 0; i < m->used; i++) {
      const tr_ent *e = &m->e[i];
      if (e->live && e->hash == h && (m->text ? tr_text_eq(e->key, k) : e->key == k)) return i;
    }
    return -1;
  }
  for (uint64_t s = h & (uint64_t)(m->slots - 1);; s = (s + 1) & (uint64_t)(m->slots - 1)) {
    int64_t at = m->idx[s];
    if (at == 0) return -1;
    const tr_ent *e = &m->e[at - 1];
    if (e->live && e->hash == h && (m->text ? tr_text_eq(e->key, k) : e->key == k)) return at - 1;
  }
}

static void tr_map_place(tr_map *m, int64_t pos) {
  if (!m->idx) return;
  uint64_t s = m->e[pos].hash & (uint64_t)(m->slots - 1);
  while (m->idx[s]) s = (s + 1) & (uint64_t)(m->slots - 1);
  m->idx[s] = pos + 1;
}

API int64_t tr_map_set(int64_t mw, int64_t k, int64_t v) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  int refs = TR_H(mw)->refs;
  uint64_t h = tr_hash(m, k);
  int64_t at = tr_map_find(m, k, h);
  if (refs & TR_VALUES) tr_retain(v);
  if (at >= 0) {
    int64_t old = m->e[at].val;
    m->e[at].val = v;
    if (refs & TR_VALUES) tr_drop(old);
    return 0;
  }
  if (refs & TR_KEYS) tr_retain(k);
  if (m->used == m->cap || (m->idx && (m->used + 1) * 2 > m->slots)) {
    /* Rebuild without the removed entries, growing if still crowded. */
    int64_t n = 0;
    for (int64_t i = 0; i < m->used; i++)
      if (m->e[i].live) m->e[n++] = m->e[i];
    m->used = n;
    if (m->cap < (n + 1) * 2) {
      while (m->cap < (n + 1) * 2) m->cap *= 2;
      if (m->e == (tr_ent *)(m + 1)) {
        tr_ent *e = tr_mem_bytes((size_t)m->cap * sizeof(tr_ent));
        memcpy(e, m->e, (size_t)n * sizeof(tr_ent));
        m->e = e;
      } else {
        m->e = tr_grow(m->e, (size_t)m->cap * sizeof(tr_ent));
      }
    }
    if (m->cap > TR_MAP_ROOM) {
      if (m->slots == 0) m->slots = 16;
      while (m->slots < m->cap * 2) m->slots *= 2;
      if (m->idx) tr_free_block(m->idx);
      m->idx = tr_mem_bytes((size_t)m->slots * 8);
      memset(m->idx, 0, (size_t)m->slots * 8);
      for (int64_t i = 0; i < n; i++) tr_map_place(m, i);
    }
  }
  tr_ent *e = &m->e[m->used];
  e->key = k;
  e->val = v;
  e->hash = h;
  e->live = 1;
  tr_map_place(m, m->used++);
  m->len++;
  return 0;
}

API int64_t tr_map_has(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  return tr_map_find(m, k, tr_hash(m, k)) >= 0;
}

API int64_t tr_map_get_or(int64_t mw, int64_t k, int64_t d) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  int64_t v = at < 0 ? d : m->e[at].val;
  return TR_H(mw)->refs & TR_VALUES ? tr_retain(v) : v;
}

API int64_t tr_map_get(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  if (at < 0) {
    char buf[160];
    if (m->text) {
      tr_text *t = (tr_text *)k;
      snprintf(buf, sizeof buf, "map has no key \"%.*s\"", (int)(t->len > 100 ? 100 : t->len), t->d);
    } else {
      snprintf(buf, sizeof buf, "map has no key %lld", (long long)k);
    }
    tr_die(buf);
  }
  return TR_H(mw)->refs & TR_VALUES ? tr_retain(m->e[at].val) : m->e[at].val;
}

API int64_t tr_map_remove(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  if (at >= 0) {
    m->e[at].live = 0;
    m->len--;
    if (TR_H(mw)->refs & TR_KEYS) tr_drop(m->e[at].key);
    if (TR_H(mw)->refs & TR_VALUES) tr_drop(m->e[at].val);
  }
  return 0;
}

API int64_t tr_map_len(int64_t mw) { return ((tr_map *)mw)->len; }

/* Keys in the order they were first added. */
API int64_t tr_map_keys(int64_t mw) {
  tr_map *m = (tr_map *)mw;
  int64_t out = tr_list_new(m->len);
  if (TR_H(mw)->refs & TR_KEYS) TR_H(out)->refs = TR_ITEMS;
  for (int64_t i = 0; i < m->used; i++)
    if (m->e[i].live) tr_push(out, m->e[i].key);
  return out;
}

/* ---- changing a value where it is ----
 *
 * Every value is its own: giving one another name, passing it or storing it
 * shares the block, and a block is changed only by whoever holds the one
 * reference to it. Compiled code and the interpreter reach what they change
 * through the address of the word that holds it (a local, a field, an item,
 * a map's value), and call tr_own on each block on the way: a block that
 * something else also refers to is copied first, and the copy put in the
 * word. A `mut` parameter is such an address. */
static int64_t tr_clone(int64_t w) {
  tr_head *h = TR_H(w);
  if (h->kind == TR_REC) {
    int64_t c = tr_alloc(h->words, (int64_t)h->mask);
    int64_t *from = (int64_t *)w, *to = (int64_t *)c;
    uint64_t m = h->mask;
    for (int i = 0; i < h->words; i++) to[i] = i < 64 && ((m >> i) & 1) ? tr_retain(from[i]) : from[i];
    return c;
  }
  if (h->kind == TR_LIST) {
    tr_list *l = (tr_list *)w;
    int64_t c = tr_list_new(l->len);
    tr_list *o = (tr_list *)c;
    memcpy(o->d, l->d, (size_t)l->len * 8);
    o->len = l->len;
    if (h->refs) tr_refs(c, TR_ITEMS);
    return c;
  }
  if (h->kind == TR_MAP) {
    tr_map *m = (tr_map *)w;
    int64_t c = tr_map_new(m->text);
    TR_H(c)->refs = h->refs;
    for (int64_t i = 0; i < m->used; i++)
      if (m->e[i].live) tr_map_set(c, m->e[i].key, m->e[i].val);
    return c;
  }
  return tr_retain(w); /* text and big integers are never changed */
}

/* The block in the word at this address, as one nothing else refers to. */
API int64_t tr_own(int64_t at) {
  int64_t *slot = (int64_t *)at, w = *slot;
  if (TR_H(w)->rc == 1) return w;
  int64_t c = tr_clone(w);
  tr_drop(w);
  *slot = c;
  return c;
}

/* The address of a list's item, and of a map's value for a key it has. */
API int64_t tr_list_slot(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return (int64_t)&l->d[i];
}

API int64_t tr_map_slot(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  if (at < 0) {
    tr_drop(tr_map_get(mw, k)); /* faults, saying which key */
    return 0;
  }
  return (int64_t)&m->e[at].val;
}

/* Pieces of t separated by any byte of seps, with no empty pieces. */
API int64_t tr_fields_on(int64_t tw, int64_t sw) {
  tr_text *t = (tr_text *)tw, *s = (tr_text *)sw;
  int64_t out = tr_ref_list(8), i = 0;
  while (i < t->len) {
    while (i < t->len && memchr(s->d, t->d[i], (size_t)s->len)) i++;
    int64_t start = i;
    while (i < t->len && !memchr(s->d, t->d[i], (size_t)s->len)) i++;
    if (i > start) tr_push_own(out, tr_text_new((int64_t)(t->d + start), i - start));
  }
  return out;
}

/* One or more bytes, all '0' to '9'. */
API int64_t tr_is_digits(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  for (int64_t i = 0; i < t->len; i++)
    if (t->d[i] < '0' || t->d[i] > '9') return 0;
  return t->len > 0;
}

API int64_t tr_is_digit(int64_t c) { return c >= '0' && c <= '9'; }
API int64_t tr_is_alpha(int64_t c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }
API int64_t tr_is_space(int64_t c) { return c == ' ' || c == '\t' || c == '\r' || c == '\n'; }

/* Stable merge sort with a Tern function deciding order: before(a, b) is
 * non-zero when a must come before b. */
typedef int64_t (*tr_before_fn)(int64_t, int64_t);

static void tr_msort_by(int64_t *v, int64_t *tmp, int64_t n, tr_before_fn before) {
  if (n < 2) return;
  int64_t h = n / 2;
  tr_msort_by(v, tmp, h, before);
  tr_msort_by(v + h, tmp, n - h, before);
  int64_t a = 0, b = h, k = 0;
  while (a < h && b < n) tmp[k++] = before(v[b], v[a]) ? v[b++] : v[a++];
  while (a < h) tmp[k++] = v[a++];
  while (b < n) tmp[k++] = v[b++];
  memcpy(v, tmp, (size_t)n * 8);
}

API int64_t tr_sort_by(int64_t lw, int64_t before) {
  tr_list *l = (tr_list *)lw;
  /* Sort a copy: the function being called may look at the list. */
  int64_t n = l->len;
  int64_t *v = tr_mem((size_t)n * 16);
  memcpy(v, l->d, (size_t)n * 8);
#ifndef TR_STATIC
  int64_t at = tr_at;
#endif
  tr_msort_by(v, v + n, n, (tr_before_fn)before);
#ifndef TR_STATIC
  tr_at = at; /* a fault below belongs to the sort_by line, not the comparison */
#endif
  if (l->len != n) tr_die("sort_by: the list changed length while it was being sorted");
  memcpy(l->d, v, (size_t)n * 8);
  tr_free_block(v);
  return 0;
}

/* A list[int] kept as a binary min-heap. */
API int64_t tr_heap_push(int64_t lw, int64_t v) {
  tr_push(lw, v);
  tr_list *l = (tr_list *)lw;
  int64_t i = l->len - 1;
  while (i > 0) {
    int64_t p = (i - 1) / 2;
    if (l->d[p] <= l->d[i]) break;
    int64_t t = l->d[p]; l->d[p] = l->d[i]; l->d[i] = t;
    i = p;
  }
  return 0;
}

API int64_t tr_heap_pop(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  if (l->len == 0) tr_die("heap_pop from an empty list");
  int64_t top = l->d[0], n = --l->len, i = 0;
  l->d[0] = l->d[n];
  for (;;) {
    int64_t a = 2 * i + 1, b = a + 1, m = i;
    if (a < n && l->d[a] < l->d[m]) m = a;
    if (b < n && l->d[b] < l->d[m]) m = b;
    if (m == i) break;
    int64_t t = l->d[m]; l->d[m] = l->d[i]; l->d[i] = t;
    i = m;
  }
  return top;
}

API int64_t tr_pad_left(int64_t tw, int64_t width, int64_t fw) {
  tr_text *t = (tr_text *)tw, *f = (tr_text *)fw;
  if (f->len != 1) tr_die("pad_left: the fill must be one byte");
  if (t->len >= width) return tr_retain(tw);
  tr_text *o = tr_mem_bytes(sizeof(tr_text) + (size_t)width);
  o->len = width;
  memset(o->d, f->d[0], (size_t)(width - t->len));
  memcpy(o->d + (width - t->len), t->d, (size_t)t->len);
  return (int64_t)o;
}

API int64_t tr_pad_right(int64_t tw, int64_t width, int64_t fw) {
  tr_text *t = (tr_text *)tw, *f = (tr_text *)fw;
  if (f->len != 1) tr_die("pad_right: the fill must be one byte");
  if (t->len >= width) return tr_retain(tw);
  tr_text *o = tr_mem_bytes(sizeof(tr_text) + (size_t)width);
  o->len = width;
  memcpy(o->d, t->d, (size_t)t->len);
  memset(o->d + t->len, f->d[0], (size_t)(width - t->len));
  return (int64_t)o;
}

/* Bits. A shift by 64 or more, or by a negative amount, gives 0 (or -1 for
 * a negative number shifted right): C leaves those undefined. */
API int64_t tr_bit_and(int64_t a, int64_t b) { return a & b; }
API int64_t tr_bit_or(int64_t a, int64_t b) { return a | b; }
API int64_t tr_bit_xor(int64_t a, int64_t b) { return a ^ b; }
API int64_t tr_shift_left(int64_t a, int64_t n) { return n < 0 || n > 63 ? 0 : (int64_t)((uint64_t)a << n); }
API int64_t tr_shift_right(int64_t a, int64_t n) { return n < 0 || n > 63 ? (a < 0 ? -1 : 0) : a >> n; }

/* Everything left on standard input, byte for byte. */
API int64_t tr_read_all(void) {
  size_t cap = 1 << 16, len = 0;
  char *buf = tr_mem_bytes(cap);
#ifdef __wasm__
  int c;
  while ((c = getchar()) != EOF) {
    if (len == cap) {
      cap *= 2;
      buf = tr_grow(buf, cap);
    }
    buf[len++] = (char)c;
  }
#else
  size_t got;
  while ((got = fread(buf + len, 1, cap - len, stdin)) > 0) {
    len += got;
    if (len == cap) {
      cap *= 2;
      buf = tr_grow(buf, cap);
    }
  }
#endif
  int64_t t = tr_text_new((int64_t)buf, (int64_t)len);
  tr_free_block(buf);
  return t;
}

/* The longest runs of ASCII letters. */
API int64_t tr_words(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t out = tr_ref_list(8), i = 0;
  while (i < t->len) {
    while (i < t->len && !tr_is_alpha((unsigned char)t->d[i])) i++;
    int64_t start = i;
    while (i < t->len && tr_is_alpha((unsigned char)t->d[i])) i++;
    if (i > start) tr_push_own(out, tr_text_new((int64_t)(t->d + start), i - start));
  }
  return out;
}

/* ---- floats: a double kept in the 64 bits of a word ---- */

static double tr_f(int64_t w) { double d; memcpy(&d, &w, 8); return d; }
static int64_t tr_w(double d) { int64_t w; memcpy(&w, &d, 8); return w; }

API int64_t tr_float_add(int64_t a, int64_t b) { return tr_w(tr_f(a) + tr_f(b)); }
API int64_t tr_float_sub(int64_t a, int64_t b) { return tr_w(tr_f(a) - tr_f(b)); }
API int64_t tr_float_mul(int64_t a, int64_t b) { return tr_w(tr_f(a) * tr_f(b)); }
API int64_t tr_float_div(int64_t a, int64_t b) { return tr_w(tr_f(a) / tr_f(b)); }
API int64_t tr_float_mod(int64_t a, int64_t b) { return tr_w(fmod(tr_f(a), tr_f(b))); }
API int64_t tr_float_lt(int64_t a, int64_t b) { return tr_f(a) < tr_f(b); }
API int64_t tr_float_le(int64_t a, int64_t b) { return tr_f(a) <= tr_f(b); }
API int64_t tr_float_gt(int64_t a, int64_t b) { return tr_f(a) > tr_f(b); }
API int64_t tr_float_ge(int64_t a, int64_t b) { return tr_f(a) >= tr_f(b); }
API int64_t tr_float_eq(int64_t a, int64_t b) { return tr_f(a) == tr_f(b); }
API int64_t tr_float_ne(int64_t a, int64_t b) { return tr_f(a) != tr_f(b); }
API int64_t tr_float_neg(int64_t a) { return tr_w(-tr_f(a)); }
API int64_t tr_float_abs(int64_t a) { return tr_w(fabs(tr_f(a))); }
API int64_t tr_float_min(int64_t a, int64_t b) { return tr_f(a) < tr_f(b) ? a : b; }
API int64_t tr_float_max(int64_t a, int64_t b) { return tr_f(a) > tr_f(b) ? a : b; }
API int64_t tr_int_to_float(int64_t n) { return tr_w((double)n); }
API int64_t tr_sqrt(int64_t a) { return tr_w(sqrt(tr_f(a))); }
static void tr_need_items(const tr_list *l, const char *what) {
  if (l->len == 0) tr_die(what);
}

API int64_t tr_sin(int64_t a) { return tr_w(sin(tr_f(a))); }
API int64_t tr_cos(int64_t a) { return tr_w(cos(tr_f(a))); }
API int64_t tr_tan(int64_t a) { return tr_w(tan(tr_f(a))); }
API int64_t tr_atan2(int64_t a, int64_t b) { return tr_w(atan2(tr_f(a), tr_f(b))); }
API int64_t tr_exp(int64_t a) { return tr_w(exp(tr_f(a))); }
API int64_t tr_ln(int64_t a) { return tr_w(log(tr_f(a))); }
API int64_t tr_log10(int64_t a) { return tr_w(log10(tr_f(a))); }
API int64_t tr_ceil(int64_t a) { return tr_w(ceil(tr_f(a))); }

API int64_t tr_sum_floats(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  double s = 0;
  for (int64_t i = 0; i < l->len; i++) s += tr_f(l->d[i]);
  return tr_w(s);
}
API int64_t tr_min_floats(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  tr_need_items(l, "min of an empty list");
  double m = tr_f(l->d[0]);
  for (int64_t i = 1; i < l->len; i++)
    if (tr_f(l->d[i]) < m) m = tr_f(l->d[i]);
  return tr_w(m);
}
API int64_t tr_max_floats(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  tr_need_items(l, "max of an empty list");
  double m = tr_f(l->d[0]);
  for (int64_t i = 1; i < l->len; i++)
    if (tr_f(l->d[i]) > m) m = tr_f(l->d[i]);
  return tr_w(m);
}

/* ---- the system: arguments, environment, files, time ----
 *
 * What can fail gives a result: [0, value] or [1, message], as `ok` and
 * `err` make. None of it exists in a page. */
static int64_t tr_ok(int64_t v, int counted) {
  int64_t *p = (int64_t *)tr_alloc(2, counted ? 2 : 0);
  p[0] = 0;
  p[1] = v;
  return (int64_t)p;
}

static int64_t tr_bad(const char *what, int64_t pathw) {
  tr_text *path = (tr_text *)pathw;
  char buf[400];
  int n = snprintf(buf, sizeof buf, "%s %.*s", what, (int)(path->len > 300 ? 300 : path->len), path->d);
  int64_t *p = (int64_t *)tr_alloc(2, 2);
  p[0] = 1;
  p[1] = tr_text_new((int64_t)buf, n);
  return (int64_t)p;
}

static int tr_argc;
static char **tr_argv;
API void tr_set_args(int argc, char **argv) {
  tr_argc = argc;
  tr_argv = argv;
}

/* The program's arguments, without its own name. */
API int64_t tr_args(void) {
  int64_t out = tr_ref_list(4);
  for (int i = 1; i < tr_argc; i++) tr_push_own(out, tr_text_new((int64_t)tr_argv[i], (int64_t)strlen(tr_argv[i])));
  return out;
}

#ifdef __wasm__
static int64_t tr_nowhere(void) { tr_die("files, the environment and the clock are not available in a page"); return 0; }
API int64_t tr_env(int64_t n) { (void)n; return tr_nowhere(); }
API int64_t tr_read_file(int64_t p) { (void)p; return tr_nowhere(); }
API int64_t tr_write_file(int64_t p, int64_t t) { (void)p; (void)t; return tr_nowhere(); }
API int64_t tr_append_file(int64_t p, int64_t t) { (void)p; (void)t; return tr_nowhere(); }
API int64_t tr_file_exists(int64_t p) { (void)p; return tr_nowhere(); }
API int64_t tr_list_dir(int64_t p) { (void)p; return tr_nowhere(); }
API int64_t tr_remove_file(int64_t p) { (void)p; return tr_nowhere(); }
API int64_t tr_now(void) { return tr_nowhere(); }
API int64_t tr_clock(void) { return tr_nowhere(); }
API int64_t tr_eprint(int64_t t) { (void)t; return tr_nowhere(); }
API int64_t tr_exit(int64_t c) { (void)c; return tr_nowhere(); }
#else

/* A text as a C string, in memory the caller frees with tr_free_block. */
static char *tr_cstr(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  char *s = tr_mem_bytes((size_t)t->len + 1);
  memcpy(s, t->d, (size_t)t->len);
  s[t->len] = 0;
  return s;
}

/* An environment variable, or "" if it is not set. */
API int64_t tr_env(int64_t nw) {
  char *n = tr_cstr(nw);
  const char *v = getenv(n);
  tr_free_block(n);
  return tr_text_new((int64_t)(v ? v : ""), v ? (int64_t)strlen(v) : 0);
}

API int64_t tr_read_file(int64_t pw) {
  char *path = tr_cstr(pw);
  FILE *f = fopen(path, "rb");
  tr_free_block(path);
  if (!f) return tr_bad(errno == ENOENT ? "no such file:" : "cannot read", pw);
  size_t cap = 1 << 16, len = 0, got;
  char *buf = tr_mem_bytes(cap);
  while ((got = fread(buf + len, 1, cap - len, f)) > 0) {
    len += got;
    if (len == cap) {
      cap *= 2;
      buf = tr_grow(buf, cap);
    }
  }
  int failed = ferror(f);
  fclose(f);
  int64_t t = tr_text_new((int64_t)buf, (int64_t)len);
  tr_free_block(buf);
  if (failed) {
    tr_drop(t);
    return tr_bad("cannot read", pw);
  }
  return tr_ok(t, 1);
}

static int64_t tr_put_file(int64_t pw, int64_t tw, const char *mode) {
  tr_text *t = (tr_text *)tw;
  char *path = tr_cstr(pw);
  FILE *f = fopen(path, mode);
  tr_free_block(path);
  if (!f) return tr_bad("cannot write", pw);
  size_t n = fwrite(t->d, 1, (size_t)t->len, f);
  if (fclose(f) != 0 || n != (size_t)t->len) return tr_bad("cannot write", pw);
  return tr_ok(t->len, 0);
}
API int64_t tr_write_file(int64_t p, int64_t t) { return tr_put_file(p, t, "wb"); }
API int64_t tr_append_file(int64_t p, int64_t t) { return tr_put_file(p, t, "ab"); }

API int64_t tr_file_exists(int64_t pw) {
  char *path = tr_cstr(pw);
  struct stat st;
  int yes = stat(path, &st) == 0;
  tr_free_block(path);
  return yes;
}

/* The names in a directory, sorted, without `.` and `..`. */
API int64_t tr_list_dir(int64_t pw) {
  char *path = tr_cstr(pw);
  DIR *d = opendir(path);
  tr_free_block(path);
  if (!d) return tr_bad("cannot list", pw);
  int64_t out = tr_ref_list(16);
  struct dirent *e;
  while ((e = readdir(d)))
    if (strcmp(e->d_name, ".") && strcmp(e->d_name, "..")) tr_push_own(out, tr_text_new((int64_t)e->d_name, (int64_t)strlen(e->d_name)));
  closedir(d);
  tr_sort(out, 1);
  return tr_ok(out, 1);
}

API int64_t tr_remove_file(int64_t pw) {
  char *path = tr_cstr(pw);
  int r = remove(path);
  tr_free_block(path);
  return r == 0 ? tr_ok(1, 0) : tr_bad("cannot remove", pw);
}

/* Seconds since the start of 1970, and seconds on a clock that only goes forward. */
API int64_t tr_now(void) { return (int64_t)time(0); }
API int64_t tr_clock(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return tr_w((double)ts.tv_sec + (double)ts.tv_nsec / 1e9);
}

API int64_t tr_eprint(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  fflush(stdout);
  fwrite(t->d, 1, (size_t)t->len, stderr);
  fputc('\n', stderr);
  return 0;
}

API int64_t tr_exit(int64_t code) {
  fflush(stdout);
  exit((int)code);
  return 0;
}
#endif

API int64_t tr_floor(int64_t a) { return tr_w(floor(tr_f(a))); }
API int64_t tr_pow(int64_t a, int64_t b) { return tr_w(pow(tr_f(a), tr_f(b))); }

static int64_t tr_float_int(double d, const char *what) {
  if (!(d >= -9223372036854775808.0 && d < 9223372036854775808.0)) {
    char buf[96];
    snprintf(buf, sizeof buf, "%s: %g does not fit in an int", what, d);
    tr_die(buf);
  }
  return (int64_t)d;
}
API int64_t tr_float_to_int(int64_t a) { return tr_float_int(trunc(tr_f(a)), "int"); }
API int64_t tr_round(int64_t a) { return tr_float_int(round(tr_f(a)), "round"); }

/* The shortest text that reads back as the same float, always with a `.` or
 * an exponent so it cannot be mistaken for an int. */
API int64_t tr_float_to_text(int64_t a) {
  double d = tr_f(a);
  char buf[40];
  if (isnan(d)) return tr_text_new((int64_t)"nan", 3);
  if (isinf(d)) return d > 0 ? tr_text_new((int64_t)"inf", 3) : tr_text_new((int64_t)"-inf", 4);
  if (d == 0) return tr_text_new((int64_t)(signbit(d) ? "-0.0" : "0.0"), signbit(d) ? 4 : 3);
  int p = 1;
  for (; p <= 17; p++) {
    snprintf(buf, sizeof buf, "%.*e", p - 1, d);
    if (strtod(buf, 0) == d) break;
  }
  /* buf is d.ddde+XX with p significant digits. Ordinary sizes are written
   * without an exponent: 100.0, 0.001, 1234.5. */
  int exp10 = atoi(strchr(buf, 'e') + 1);
  if (exp10 >= -5 && exp10 < 16) {
    int decimals = p - 1 - exp10;
    snprintf(buf, sizeof buf, "%.*f", decimals < 1 ? 1 : decimals, d);
  }
  return tr_text_new((int64_t)buf, (int64_t)strlen(buf));
}

API int64_t tr_print_float(int64_t a) {
  int64_t t = tr_float_to_text(a);
  tr_print_text(t);
  return tr_drop(t);
}

/* Whether parse_float would accept it. */
API int64_t tr_is_float(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  char buf[64], *end;
  if (t->len == 0 || t->len >= (int64_t)sizeof buf || tr_blank(t->d[0])) return 0;
  memcpy(buf, t->d, (size_t)t->len);
  buf[t->len] = 0;
  strtod(buf, &end);
  return !(*end || !strpbrk(buf, "0123456789") || strpbrk(buf, "xXnNiI"));
}

API int64_t tr_parse_float(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  char buf[64], *end;
  if (t->len == 0 || t->len >= (int64_t)sizeof buf || tr_blank(t->d[0])) tr_die("parse_float: not a number");
  memcpy(buf, t->d, (size_t)t->len);
  buf[t->len] = 0;
  double d = strtod(buf, &end);
  if (*end || !strpbrk(buf, "0123456789") || strpbrk(buf, "xXnNiI")) tr_die("parse_float: not a number");
  return tr_w(d);
}

/* ---- results: [0, value] or [1, message] ---- */
API int64_t tr_is_ok(int64_t r) { return ((int64_t *)r)[0] == 0; }

/* ---- big integers: sign and magnitude, base 1e9, lowest part first ---- */
#define TR_BASE 1000000000u
typedef struct { int64_t sign; int64_t n; uint32_t d[]; } tr_big; /* sign is -1, 0 or 1 */

static tr_big *tr_big_alloc(int64_t n) {
  tr_big *b = tr_mem_bytes(sizeof(tr_big) + (size_t)n * 4);
  TR_H(b)->refs = 1; /* a big integer, not text: tr_eq needs to know */
  b->sign = 1;
  b->n = n;
  memset(b->d, 0, (size_t)n * 4);
  return b;
}

static tr_big *tr_big_trim(tr_big *b, int64_t sign) {
  while (b->n > 0 && b->d[b->n - 1] == 0) b->n--;
  b->sign = b->n == 0 ? 0 : sign;
  return b;
}

static int tr_mag_cmp(const tr_big *a, const tr_big *b) {
  if (a->n != b->n) return a->n < b->n ? -1 : 1;
  for (int64_t i = a->n - 1; i >= 0; i--)
    if (a->d[i] != b->d[i]) return a->d[i] < b->d[i] ? -1 : 1;
  return 0;
}

static tr_big *tr_mag_add(const tr_big *a, const tr_big *b) {
  int64_t n = (a->n > b->n ? a->n : b->n) + 1;
  tr_big *r = tr_big_alloc(n);
  uint64_t carry = 0;
  for (int64_t i = 0; i < n; i++) {
    uint64_t s = carry + (i < a->n ? a->d[i] : 0) + (i < b->n ? b->d[i] : 0);
    r->d[i] = (uint32_t)(s % TR_BASE);
    carry = s / TR_BASE;
  }
  return r;
}

/* a - b for magnitudes with a >= b */
static tr_big *tr_mag_sub(const tr_big *a, const tr_big *b) {
  tr_big *r = tr_big_alloc(a->n);
  int64_t borrow = 0;
  for (int64_t i = 0; i < a->n; i++) {
    int64_t s = (int64_t)a->d[i] - borrow - (i < b->n ? (int64_t)b->d[i] : 0);
    borrow = s < 0;
    r->d[i] = (uint32_t)(s + (borrow ? TR_BASE : 0));
  }
  return r;
}

static int64_t tr_big_addsub(int64_t aw, int64_t bw, int64_t bsign) {
  tr_big *a = (tr_big *)aw, *b = (tr_big *)bw;
  int64_t sb = b->sign * bsign;
  if (sb == 0) return tr_retain(aw);
  if (a->sign == 0) {
    if (bsign == 1) return tr_retain(bw);
    tr_big *r = tr_big_alloc(b->n);
    memcpy(r->d, b->d, (size_t)b->n * 4);
    return (int64_t)tr_big_trim(r, sb);
  }
  if (a->sign == sb) return (int64_t)tr_big_trim(tr_mag_add(a, b), a->sign);
  int c = tr_mag_cmp(a, b);
  if (c == 0) return (int64_t)tr_big_trim(tr_big_alloc(0), 0);
  return c > 0 ? (int64_t)tr_big_trim(tr_mag_sub(a, b), a->sign) : (int64_t)tr_big_trim(tr_mag_sub(b, a), sb);
}
API int64_t tr_big_add(int64_t a, int64_t b) { return tr_big_addsub(a, b, 1); }
API int64_t tr_big_sub(int64_t a, int64_t b) { return tr_big_addsub(a, b, -1); }

API int64_t tr_big_mul(int64_t aw, int64_t bw) {
  tr_big *a = (tr_big *)aw, *b = (tr_big *)bw;
  tr_big *r = tr_big_alloc(a->n + b->n);
  for (int64_t i = 0; i < a->n; i++) {
    uint64_t carry = 0;
    for (int64_t j = 0; j < b->n || carry; j++) {
      uint64_t cur = r->d[i + j] + carry + (j < b->n ? (uint64_t)a->d[i] * b->d[j] : 0);
      r->d[i + j] = (uint32_t)(cur % TR_BASE);
      carry = cur / TR_BASE;
    }
  }
  return (int64_t)tr_big_trim(r, a->sign * b->sign);
}

static int tr_big_cmp(int64_t aw, int64_t bw) {
  tr_big *a = (tr_big *)aw, *b = (tr_big *)bw;
  if (a->sign != b->sign) return a->sign < b->sign ? -1 : 1;
  return a->sign >= 0 ? tr_mag_cmp(a, b) : tr_mag_cmp(b, a);
}
API int64_t tr_big_lt(int64_t a, int64_t b) { return tr_big_cmp(a, b) < 0; }
API int64_t tr_big_le(int64_t a, int64_t b) { return tr_big_cmp(a, b) <= 0; }
API int64_t tr_big_gt(int64_t a, int64_t b) { return tr_big_cmp(a, b) > 0; }
API int64_t tr_big_ge(int64_t a, int64_t b) { return tr_big_cmp(a, b) >= 0; }
API int64_t tr_big_eq(int64_t a, int64_t b) { return tr_big_cmp(a, b) == 0; }
API int64_t tr_big_ne(int64_t a, int64_t b) { return tr_big_cmp(a, b) != 0; }

API int64_t tr_big_neg(int64_t aw) {
  tr_big *a = (tr_big *)aw;
  tr_big *r = tr_big_alloc(a->n);
  memcpy(r->d, a->d, (size_t)a->n * 4);
  return (int64_t)tr_big_trim(r, -a->sign);
}

API int64_t tr_big_abs(int64_t aw) { return ((tr_big *)aw)->sign < 0 ? tr_big_neg(aw) : tr_retain(aw); }

API int64_t tr_int_to_big(int64_t v) {
  uint64_t m = v < 0 ? 0 - (uint64_t)v : (uint64_t)v;
  tr_big *r = tr_big_alloc(3);
  for (int i = 0; i < 3; i++) {
    r->d[i] = (uint32_t)(m % TR_BASE);
    m /= TR_BASE;
  }
  return (int64_t)tr_big_trim(r, v < 0 ? -1 : 1);
}

/* magnitude times a small number, plus a small number, in place (r has room) */
static void tr_mag_muladd(tr_big *r, uint32_t mul, uint32_t add) {
  uint64_t carry = add;
  for (int64_t i = 0; i < r->n; i++) {
    uint64_t cur = (uint64_t)r->d[i] * mul + carry;
    r->d[i] = (uint32_t)(cur % TR_BASE);
    carry = cur / TR_BASE;
  }
}

/* Truncating division of magnitudes, one base-1e9 digit of the quotient at a
 * time, each found by bisection. Simple, and fast enough for a few thousand
 * digits. */
static void tr_mag_divmod(const tr_big *a, const tr_big *b, tr_big **q, tr_big **rem) {
  tr_big *quo = tr_big_alloc(a->n);
  tr_big *r = tr_big_alloc(0);
  for (int64_t i = a->n - 1; i >= 0; i--) {
    /* r = r * BASE + a[i]: one place up, with a[i] in the lowest place */
    tr_big *nr = tr_big_alloc(r->n + 1);
    memcpy(nr->d + 1, r->d, (size_t)r->n * 4);
    nr->d[0] = a->d[i];
    tr_drop((int64_t)r);
    r = tr_big_trim(nr, 1);
    uint32_t lo = 0, hi = TR_BASE - 1;
    while (lo < hi) {
      uint32_t mid = lo + (hi - lo + 1) / 2;
      tr_big *t = tr_big_alloc(b->n + 1);
      memcpy(t->d, b->d, (size_t)b->n * 4);
      tr_mag_muladd(t, mid, 0);
      if (tr_mag_cmp(tr_big_trim(t, 1), r) <= 0) lo = mid; else hi = mid - 1;
      tr_drop((int64_t)t);
    }
    quo->d[i] = lo;
    if (lo) {
      tr_big *t = tr_big_alloc(b->n + 1);
      memcpy(t->d, b->d, (size_t)b->n * 4);
      tr_mag_muladd(t, lo, 0);
      tr_big *less = tr_big_trim(tr_mag_sub(r, tr_big_trim(t, 1)), 1);
      tr_drop((int64_t)t);
      tr_drop((int64_t)r);
      r = less;
    }
  }
  *q = quo;
  *rem = r;
}

/* Like ints: the quotient truncates toward zero, the remainder takes the
 * sign of the left operand. */
API int64_t tr_big_div(int64_t aw, int64_t bw) {
  tr_big *a = (tr_big *)aw, *b = (tr_big *)bw, *q, *r;
  if (b->sign == 0) tr_die("division by zero");
  tr_mag_divmod(a, b, &q, &r);
  tr_drop((int64_t)r);
  return (int64_t)tr_big_trim(q, a->sign * b->sign);
}

API int64_t tr_big_mod(int64_t aw, int64_t bw) {
  tr_big *a = (tr_big *)aw, *b = (tr_big *)bw, *q, *r;
  if (b->sign == 0) tr_die("remainder by zero");
  tr_mag_divmod(a, b, &q, &r);
  tr_drop((int64_t)q);
  return (int64_t)tr_big_trim(r, a->sign);
}

API int64_t tr_big_pow(int64_t aw, int64_t n) {
  if (n < 0) tr_die("big_pow: the power is negative");
  int64_t result = tr_int_to_big(1), base = tr_retain(aw);
  while (n > 0) {
    if (n & 1) {
      int64_t next = tr_big_mul(result, base);
      tr_drop(result);
      result = next;
    }
    n >>= 1;
    if (n) {
      int64_t next = tr_big_mul(base, base);
      tr_drop(base);
      base = next;
    }
  }
  tr_drop(base);
  return result;
}

API int64_t tr_parse_big(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t i = 0, sign = 1;
  if (i < t->len && (t->d[i] == '-' || t->d[i] == '+')) sign = t->d[i++] == '-' ? -1 : 1;
  if (i == t->len) tr_die("parse_big: not a number");
  int64_t digits = t->len - i;
  tr_big *r = tr_big_alloc(digits / 9 + 1);
  /* Take nine digits at a time from the right. */
  for (int64_t end = t->len, k = 0; end > i; end -= 9, k++) {
    int64_t start = end - 9 < i ? i : end - 9;
    uint32_t v = 0;
    for (int64_t j = start; j < end; j++) {
      if (t->d[j] < '0' || t->d[j] > '9') tr_die("parse_big: not a number");
      v = v * 10 + (uint32_t)(t->d[j] - '0');
    }
    r->d[k] = v;
  }
  return (int64_t)tr_big_trim(r, sign);
}

API int64_t tr_big_to_text(int64_t aw) {
  tr_big *a = (tr_big *)aw;
  if (a->sign == 0) return tr_text_new((int64_t)"0", 1);
  char *buf = tr_mem_bytes((size_t)a->n * 9 + 2), *p = buf;
  if (a->sign < 0) *p++ = '-';
  p += sprintf(p, "%u", a->d[a->n - 1]);
  for (int64_t i = a->n - 2; i >= 0; i--) p += sprintf(p, "%09u", a->d[i]);
  int64_t t = tr_text_new((int64_t)buf, p - buf);
  tr_free_block(buf);
  return t;
}

API int64_t tr_print_big(int64_t a) {
  int64_t t = tr_big_to_text(a);
  tr_print_text(t);
  return tr_drop(t);
}

API int64_t tr_big_to_int(int64_t aw) {
  tr_big *a = (tr_big *)aw;
  uint64_t m = 0;
  int fits = a->n <= 3;
  for (int64_t i = a->n - 1; fits && i >= 0; i--) {
    if (m > (UINT64_MAX - a->d[i]) / TR_BASE) fits = 0; else m = m * TR_BASE + a->d[i];
  }
  if (!fits || m > (uint64_t)INT64_MAX + (a->sign < 0)) tr_die("to_int: the number does not fit in an int");
  return a->sign < 0 ? (int64_t)(0 - m) : (int64_t)m;
}

/* ---- calling a function by its definition id ----
 * A function value is the id. This is how Tern calls one held in a variable
 * and how Rust calls back into Tern. In development the id goes through the
 * slot table (or back into the interpreter); a release build has a table of
 * all its functions. */
/* ---- more for text, lists and maps ---- */

static int tr_same(int64_t a, int64_t b);

API int64_t tr_starts_with(int64_t tw, int64_t pw) {
  tr_text *t = (tr_text *)tw, *p = (tr_text *)pw;
  return p->len <= t->len && memcmp(t->d, p->d, (size_t)p->len) == 0;
}

API int64_t tr_ends_with(int64_t tw, int64_t pw) {
  tr_text *t = (tr_text *)tw, *p = (tr_text *)pw;
  return p->len <= t->len && memcmp(t->d + t->len - p->len, p->d, (size_t)p->len) == 0;
}

API int64_t tr_text_contains(int64_t tw, int64_t sw) { return tr_find(tw, sw) >= 0; }

/* Every occurrence of `from`, left to right and not overlapping, becomes `to`. */
API int64_t tr_replace(int64_t tw, int64_t fw, int64_t ow) {
  tr_text *t = (tr_text *)tw, *f = (tr_text *)fw, *o = (tr_text *)ow;
  if (f->len == 0) return tr_retain(tw); /* nothing to look for: nothing changes */
  int64_t n = 0;
  for (int64_t i = 0; i + f->len <= t->len;) {
    if (memcmp(t->d + i, f->d, (size_t)f->len) == 0) { n++; i += f->len; } else i++;
  }
  if (n == 0) return tr_retain(tw);
  tr_text *r = tr_mem_bytes(sizeof(tr_text) + (size_t)(t->len + n * (o->len - f->len)));
  r->len = t->len + n * (o->len - f->len);
  char *p = r->d;
  for (int64_t i = 0; i < t->len;) {
    if (i + f->len <= t->len && memcmp(t->d + i, f->d, (size_t)f->len) == 0) {
      memcpy(p, o->d, (size_t)o->len);
      p += o->len;
      i += f->len;
    } else {
      *p++ = t->d[i++];
    }
  }
  return (int64_t)r;
}

/* The position of the first item equal to x, or -1. */
API int64_t tr_list_index_of(int64_t lw, int64_t x) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if (TR_H(lw)->refs) {
    for (int64_t i = 0; i < l->len; i++)
      if (tr_same(l->d[i], x)) return i;
  } else {
    for (int64_t i = 0; i < l->len; i++)
      if (l->d[i] == x) return i;
  }
  return -1;
}

API int64_t tr_list_contains(int64_t lw, int64_t x) { return tr_list_index_of(lw, x) >= 0; }

/* `a + b`: a new list, the items of a then those of b. */
API int64_t tr_list_concat(int64_t aw, int64_t bw) {
  tr_list *a = (tr_list *)aw, *b = (tr_list *)bw;
  int64_t out = tr_list_new(a->len + b->len);
  tr_list *o = (tr_list *)out;
  memcpy(o->d, a->d, (size_t)a->len * 8);
  memcpy(o->d + a->len, b->d, (size_t)b->len * 8);
  o->len = a->len + b->len;
  if (TR_H(aw)->refs || TR_H(bw)->refs) tr_refs(out, TR_ITEMS);
  return out;
}

API int64_t tr_sum_ints(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  uint64_t s = 0;
  for (int64_t i = 0; i < l->len; i++) s += (uint64_t)l->d[i];
  return (int64_t)s;
}

API int64_t tr_min_ints(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  tr_need_items(l, "min of an empty list");
  int64_t m = l->d[0];
  for (int64_t i = 1; i < l->len; i++)
    if (l->d[i] < m) m = l->d[i];
  return m;
}

API int64_t tr_max_ints(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  tr_need_items(l, "max of an empty list");
  int64_t m = l->d[0];
  for (int64_t i = 1; i < l->len; i++)
    if (l->d[i] > m) m = l->d[i];
  return m;
}

/* A map's values, in the order their keys were first added. */
API int64_t tr_map_values(int64_t mw) {
  tr_map *m = (tr_map *)mw;
  int64_t out = tr_list_new(m->len);
  if (TR_H(mw)->refs & TR_VALUES) TR_H(out)->refs = TR_ITEMS;
  for (int64_t i = 0; i < m->used; i++)
    if (m->e[i].live) tr_push(out, m->e[i].val);
  return out;
}

static int64_t tr_sort(int64_t lw, int text);

/* A sorted copy. */
API int64_t tr_sorted_ints(int64_t lw) {
  int64_t out = tr_slice(lw, 0, ((tr_list *)lw)->len);
  tr_sort(out, 0);
  return out;
}
API int64_t tr_sorted_texts(int64_t lw) {
  int64_t out = tr_slice(lw, 0, ((tr_list *)lw)->len);
  tr_sort(out, 1);
  return out;
}

/* ---- equality ----
 *
 * Two values of one type are equal when they hold the same things: the same
 * fields, items in the same order, the same keys with equal values. The
 * checker has refused types that hold a float, a function or a Rust value,
 * so every word here is either a number to compare or a block to look into. */
static int tr_big_cmp(int64_t aw, int64_t bw);

static int tr_same(int64_t a, int64_t b) {
  if (a == b) return 1;
  tr_head *ha = TR_H(a), *hb = TR_H(b);
  if (ha->kind != hb->kind) return 0;
  switch (ha->kind) {
    case TR_RAW:
      return ha->refs ? tr_big_cmp(a, b) == 0 : (int)tr_text_eq(a, b);
    case TR_REC: {
      /* The same type; for an enum, the tag comes first and differs
       * before any field is reached. */
      int64_t *x = (int64_t *)a, *y = (int64_t *)b;
      int n = ha->words < hb->words ? ha->words : hb->words;
      for (int i = 0; i < n; i++) {
        if (i < 64 && ((ha->mask >> i) & 1)) {
          if (!tr_same(x[i], y[i])) return 0;
        } else if (x[i] != y[i]) {
          return 0;
        }
      }
      return 1;
    }
    case TR_LIST: {
      tr_list *x = (tr_list *)a, *y = (tr_list *)b;
      if (x->len != y->len) return 0;
      if (!ha->refs) return memcmp(x->d, y->d, (size_t)x->len * 8) == 0;
      for (int64_t i = 0; i < x->len; i++)
        if (!tr_same(x->d[i], y->d[i])) return 0;
      return 1;
    }
    default: {
      tr_map *x = (tr_map *)a, *y = (tr_map *)b;
      if (x->len != y->len) return 0;
      for (int64_t i = 0; i < x->used; i++) {
        if (!x->e[i].live) continue;
        int64_t at = tr_map_find(y, x->e[i].key, x->e[i].hash);
        if (at < 0) return 0;
        if (ha->refs & TR_VALUES ? !tr_same(x->e[i].val, y->e[at].val) : x->e[i].val != y->e[at].val) return 0;
      }
      return 1;
    }
  }
}

API int64_t tr_eq(int64_t a, int64_t b) { return tr_same(a, b); }

/* `a == b` for two values of a type parameter. */
API int64_t tr_eq_any(int64_t a, int64_t b, int64_t counted) { return counted ? tr_same(a, b) : a == b; }

/* An argument read before a later argument of the same call changes the
 * variable it came from: the caller takes a reference of its own, so that
 * what it passes is the value as it was. The checker adds this. */
API int64_t tr_held(int64_t w) { return tr_retain(w); }

/* `copy` of a number is the number. */
API int64_t tr_itself(int64_t w) { return w; }

/* Shifts and turns of all 64 bits, with no sign: what hashes and random
 * generators are written with. */
API int64_t tr_ushift_right(int64_t a, int64_t n) { return n < 0 || n > 63 ? 0 : (int64_t)((uint64_t)a >> n); }
API int64_t tr_rotate_left(int64_t a, int64_t n) {
  n &= 63;
  return n == 0 ? a : (int64_t)(((uint64_t)a << n) | ((uint64_t)a >> (64 - n)));
}

/* `copy(v)`: v as a value of the caller's own, which sharing already makes it. */
API int64_t tr_copy(int64_t w) { return tr_retain(w); }

#ifdef TR_STATIC
extern void *tr_fn_table[];
#endif

API int64_t tr_call(int64_t id, int64_t *a, int64_t n) {
#ifdef TR_STATIC
  void *f = tr_fn_table[id];
#else
  int64_t at = tr_at;
  void *f = tr_slots[id];
  if (!f) {
    int64_t r = tr_host(id, a, n);
    tr_at = at;
    return r;
  }
#endif
  int64_t r = 0;
  switch (n) {
    case 0: r = ((int64_t (*)(void))f)(); break;
    case 1: r = ((int64_t (*)(int64_t))f)(a[0]); break;
    case 2: r = ((int64_t (*)(int64_t, int64_t))f)(a[0], a[1]); break;
    case 3: r = ((int64_t (*)(int64_t, int64_t, int64_t))f)(a[0], a[1], a[2]); break;
    case 4: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3]); break;
    case 5: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4]); break;
    case 6: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5]); break;
    case 7: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]); break;
    case 8: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]); break;
    case 9: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8]); break;
    case 10: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9]); break;
    case 11: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10]); break;
    case 12: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11]); break;
    case 13: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12]); break;
    case 14: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13]); break;
    case 15: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14]); break;
    default: r = ((int64_t (*)(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t))f)(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], a[12], a[13], a[14], a[15]); break;
  }
#ifndef TR_STATIC
  tr_at = at;
#endif
  return r;
}
static int64_t tn_f221(int64_t v0);
static int64_t tn_f223(int64_t v0);
static int64_t tn_f229(int64_t v0, int64_t v1);
static int64_t tn_f230(int64_t v0);
static int64_t tn_f231(int64_t v0);
static int64_t tn_f232(int64_t v0);
static int64_t tn_f233(int64_t v0, int64_t v1, int64_t v2, int64_t v3, int64_t v4, int64_t v5, int64_t v6);
static int64_t tn_f234(int64_t v0, int64_t v1);
static int64_t tn_f235(int64_t v0);
static int64_t tn_f236(int64_t v0);
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[17]; } s221_1 = { UINT32_MAX, 0, 0, 0, 0, 16, "\060\061\062\063\064\065\066\067\070\071\101\102\103\104\105\106" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[2]; } s223_1 = { UINT32_MAX, 0, 0, 0, 0, 1, "\045" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[1]; } s223_2 = { UINT32_MAX, 0, 0, 0, 0, 0, "" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[20]; } s230_1 = { UINT32_MAX, 0, 0, 0, 0, 19, "\140\164\151\164\154\145\140\040\151\163\040\162\145\161\165\151\162\145\144" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[34]; } s230_2 = { UINT32_MAX, 0, 0, 0, 0, 33, "\140\164\151\164\154\145\140\040\151\163\040\154\157\156\147\145\162\040\164\150\141\156\040\062\060\060\060\040\142\171\164\145\163" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[2]; } s230_3 = { UINT32_MAX, 0, 0, 0, 0, 1, "\012" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[25]; } s230_4 = { UINT32_MAX, 0, 0, 0, 0, 24, "\140\164\151\164\154\145\140\040\155\165\163\164\040\142\145\040\157\156\145\040\154\151\156\145" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[19]; } s231_1 = { UINT32_MAX, 0, 0, 0, 0, 18, "\140\164\145\170\164\140\040\151\163\040\162\145\161\165\151\162\145\144" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[33]; } s231_2 = { UINT32_MAX, 0, 0, 0, 0, 32, "\140\164\145\170\164\140\040\151\163\040\154\157\156\147\145\162\040\164\150\141\156\040\062\060\060\060\040\142\171\164\145\163" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[3]; } s232_1 = { UINT32_MAX, 0, 0, 0, 0, 2, "\054\040" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[4]; } s233_1 = { UINT32_MAX, 0, 0, 0, 0, 3, "\141\154\154" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[2]; } s236_1 = { UINT32_MAX, 0, 0, 0, 0, 1, "\075" };
static const struct { uint32_t rc; uint8_t kind, refs; uint16_t words; uint64_t mask; int64_t len; char d[2]; } s236_2 = { UINT32_MAX, 0, 0, 0, 0, 1, "\046" };
// hex_digit
static int64_t tn_f221(int64_t v0) {
  int64_t res = 0;
  int64_t t1 = (int64_t)((uint64_t)v0 + (uint64_t)INT64_C(1));
  int64_t t2 = tr_substr((int64_t)&s221_1.len, v0, t1);
  res = t2;
  goto out;
out:
  return res;
}
// url_encode
static int64_t tn_f223(int64_t v0) {
  int64_t v1 = 0;
  int64_t v2 = 0;
  int64_t v3 = 0;
  int64_t res = 0;
  int64_t t1 = tr_list_new(0);
  tr_refs(t1, 1);
  v1 = t1;
  {
    int64_t t2 = tr_text_len(v0);
    int64_t t3 = t2;
    for (v2 = INT64_C(0); v2 < t3; v2++) {
      int64_t t4 = tr_ord(v0, v2);
      v3 = t4;
      int64_t t5 = tr_is_alpha(v3);
      int64_t t6 = t5;
      if (!t6) {
        int64_t t7 = tr_is_digit(v3);
        t6 = t7;
      }
      int64_t t8 = t6;
      if (!t8) {
        int64_t t9 = v3 == 45;
        t8 = t9;
      }
      int64_t t10 = t8;
      if (!t10) {
        int64_t t11 = v3 == 95;
        t10 = t11;
      }
      int64_t t12 = t10;
      if (!t12) {
        int64_t t13 = v3 == 46;
        t12 = t13;
      }
      int64_t t14 = t12;
      if (!t14) {
        int64_t t15 = v3 == 126;
        t14 = t15;
      }
      if (t14) {
        int64_t t16 = tr_chr(v3);
        int64_t t17 = tr_push(tr_own((int64_t)&v1), t16);
        tr_drop(t16);
      } else {
        int64_t t18 = tr_div(v3, INT64_C(16));
        int64_t t19 = tn_f221(t18);
        int64_t t20 = tr_text_concat((int64_t)&s223_1.len, t19);
        tr_drop(t19);
        int64_t t21 = tr_mod(v3, INT64_C(16));
        int64_t t22 = tn_f221(t21);
        int64_t t23 = tr_text_concat(t20, t22);
        tr_drop(t20);
        tr_drop(t22);
        int64_t t24 = tr_push(tr_own((int64_t)&v1), t23);
        tr_drop(t23);
      }
    }
  }
  int64_t t25 = tr_join(v1, (int64_t)&s223_2.len);
  res = t25;
  tr_drop(v1);
  goto out;
  tr_drop(v1);
out:
  return res;
}
// contains
static int64_t tn_f229(int64_t v0, int64_t v1) {
  int64_t v2 = 0;
  int64_t h0 = 0;
  int64_t res = 0;
  {
    int64_t t1 = tr_retain(v0);
    h0 = t1;
    int64_t t2 = 0;
    for (; t2 < tr_list_len(h0); t2++) {
      int64_t t3 = tr_list_get(h0, t2);
      v2 = t3;
      int64_t t4 = tr_text_eq(v2, v1);
      if (t4) {
        res = 1;
        tr_drop(v2);
        tr_drop(h0);
        goto out;
      }
      tr_drop(v2);
    }
    tr_drop(h0);
    h0 = 0;
  }
  res = 0;
  tr_drop(h0);
  goto out;
  tr_drop(h0);
out:
  return res;
}
// check_title
static int64_t tn_f230(int64_t v0) {
  int64_t v1 = 0;
  int64_t res = 0;
  int64_t t1 = tr_trim(v0);
  v1 = t1;
  int64_t t2 = tr_text_len(v1);
  int64_t t3 = t2 == INT64_C(0);
  if (t3) {
    int64_t t4 = tr_alloc(2, UINT64_C(2));
    ((int64_t *)t4)[0] = 1;
    ((int64_t *)t4)[1] = (int64_t)&s230_1.len;
    res = t4;
    tr_drop(v1);
    goto out;
  }
  int64_t t5 = tr_text_len(v1);
  int64_t t6 = t5 > INT64_C(2000);
  if (t6) {
    int64_t t7 = tr_alloc(2, UINT64_C(2));
    ((int64_t *)t7)[0] = 1;
    ((int64_t *)t7)[1] = (int64_t)&s230_2.len;
    res = t7;
    tr_drop(v1);
    goto out;
  }
  int64_t t8 = tr_find(v1, (int64_t)&s230_3.len);
  int64_t t9 = t8 >= INT64_C(0);
  if (t9) {
    int64_t t10 = tr_alloc(2, UINT64_C(2));
    ((int64_t *)t10)[0] = 1;
    ((int64_t *)t10)[1] = (int64_t)&s230_4.len;
    res = t10;
    tr_drop(v1);
    goto out;
  }
  int64_t t11 = tr_retain(v1);
  int64_t t12 = tr_alloc(2, UINT64_C(2));
  ((int64_t *)t12)[0] = 0;
  ((int64_t *)t12)[1] = t11;
  res = t12;
  tr_drop(v1);
  goto out;
  tr_drop(v1);
out:
  return res;
}
// check_comment
static int64_t tn_f231(int64_t v0) {
  int64_t v1 = 0;
  int64_t res = 0;
  int64_t t1 = tr_trim(v0);
  v1 = t1;
  int64_t t2 = tr_text_len(v1);
  int64_t t3 = t2 == INT64_C(0);
  if (t3) {
    int64_t t4 = tr_alloc(2, UINT64_C(2));
    ((int64_t *)t4)[0] = 1;
    ((int64_t *)t4)[1] = (int64_t)&s231_1.len;
    res = t4;
    tr_drop(v1);
    goto out;
  }
  int64_t t5 = tr_text_len(v1);
  int64_t t6 = t5 > INT64_C(2000);
  if (t6) {
    int64_t t7 = tr_alloc(2, UINT64_C(2));
    ((int64_t *)t7)[0] = 1;
    ((int64_t *)t7)[1] = (int64_t)&s231_2.len;
    res = t7;
    tr_drop(v1);
    goto out;
  }
  int64_t t8 = tr_retain(v1);
  int64_t t9 = tr_alloc(2, UINT64_C(2));
  ((int64_t *)t9)[0] = 0;
  ((int64_t *)t9)[1] = t8;
  res = t9;
  tr_drop(v1);
  goto out;
  tr_drop(v1);
out:
  return res;
}
// normalize_labels
static int64_t tn_f232(int64_t v0) {
  int64_t v1 = 0;
  int64_t v2 = 0;
  int64_t h0 = 0;
  int64_t res = 0;
  int64_t t1 = tr_list_new(0);
  tr_refs(t1, 1);
  v1 = t1;
  {
    int64_t t2 = tr_lower(v0);
    int64_t t3 = tr_fields_on(t2, (int64_t)&s232_1.len);
    tr_drop(t2);
    h0 = t3;
    int64_t t4 = 0;
    for (; t4 < tr_list_len(h0); t4++) {
      int64_t t5 = tr_list_get(h0, t4);
      v2 = t5;
      int64_t t6 = tr_retain(v1);
      int64_t t7 = tr_retain(v2);
      int64_t t8 = tn_f229(t6, t7);
      tr_drop(t6);
      tr_drop(t7);
      int64_t t9 = !t8;
      if (t9) {
        int64_t t10 = tr_retain(v2);
        int64_t t11 = tr_push(tr_own((int64_t)&v1), t10);
        tr_drop(t10);
      }
      tr_drop(v2);
    }
    tr_drop(h0);
    h0 = 0;
  }
  int64_t t12 = tr_sort_texts(tr_own((int64_t)&v1));
  res = v1;
  tr_drop(h0);
  goto out;
  tr_drop(h0);
  tr_drop(v1);
out:
  return res;
}
// matches
static int64_t tn_f233(int64_t v0, int64_t v1, int64_t v2, int64_t v3, int64_t v4, int64_t v5, int64_t v6) {
  int64_t v7 = 0;
  int64_t v8 = 0;
  int64_t res = 0;
  int64_t t1 = tr_text_eq(v4, (int64_t)&s233_1.len);
  int64_t t2 = !t1;
  int64_t t3 = t2;
  if (t3) {
    int64_t t4 = tr_text_eq(v4, v2);
    int64_t t5 = !t4;
    t3 = t5;
  }
  if (t3) {
    res = 0;
    goto out;
  }
  int64_t t6 = tr_lower(v5);
  v7 = t6;
  int64_t t7 = tr_text_len(v7);
  int64_t t8 = t7 > INT64_C(0);
  int64_t t9 = t8;
  if (t9) {
    int64_t t10 = tr_retain(v3);
    int64_t t11 = tr_retain(v7);
    int64_t t12 = tn_f229(t10, t11);
    tr_drop(t10);
    tr_drop(t11);
    int64_t t13 = !t12;
    t9 = t13;
  }
  if (t9) {
    res = 0;
    tr_drop(v7);
    goto out;
  }
  int64_t t14 = tr_lower(v6);
  v8 = t14;
  int64_t t15 = tr_text_len(v8);
  int64_t t16 = t15 == INT64_C(0);
  int64_t t17 = t16;
  if (!t17) {
    int64_t t18 = tr_lower(v0);
    int64_t t19 = tr_find(t18, v8);
    tr_drop(t18);
    int64_t t20 = t19 >= INT64_C(0);
    t17 = t20;
  }
  int64_t t21 = t17;
  if (!t21) {
    int64_t t22 = tr_lower(v1);
    int64_t t23 = tr_find(t22, v8);
    tr_drop(t22);
    int64_t t24 = t23 >= INT64_C(0);
    t21 = t24;
  }
  res = t21;
  tr_drop(v8);
  tr_drop(v7);
  goto out;
  tr_drop(v8);
  tr_drop(v7);
out:
  return res;
}
// more_common
static int64_t tn_f234(int64_t v0, int64_t v1) {
  int64_t res = 0;
  int64_t t1 = ((int64_t *)v0)[1];
  int64_t t2 = ((int64_t *)v1)[1];
  int64_t t3 = t1 > t2;
  int64_t t4 = t3;
  if (!t4) {
    int64_t t5 = ((int64_t *)v0)[1];
    int64_t t6 = ((int64_t *)v1)[1];
    int64_t t7 = t5 == t6;
    int64_t t8 = t7;
    if (t8) {
      int64_t t9 = tr_retain(((int64_t *)v0)[0]);
      int64_t t10 = tr_retain(((int64_t *)v1)[0]);
      int64_t t11 = tr_text_cmp(t9, t10);
      tr_drop(t9);
      tr_drop(t10);
      int64_t t12 = t11 < INT64_C(0);
      t8 = t12;
    }
    t4 = t8;
  }
  res = t4;
  goto out;
out:
  return res;
}
// rank_labels
static int64_t tn_f235(int64_t v0) {
  int64_t v1 = 0;
  int64_t v2 = 0;
  int64_t v3 = 0;
  int64_t v4 = 0;
  int64_t h0 = 0;
  int64_t h1 = 0;
  int64_t res = 0;
  int64_t t1 = tr_map_new(1);
  v1 = t1;
  {
    int64_t t2 = tr_retain(v0);
    h0 = t2;
    int64_t t3 = 0;
    for (; t3 < tr_list_len(h0); t3++) {
      int64_t t4 = tr_list_get(h0, t3);
      v2 = t4;
      int64_t t5 = tr_retain(v2);
      int64_t t6 = tr_map_get_or(v1, v2, INT64_C(0));
      int64_t t7 = (int64_t)((uint64_t)t6 + (uint64_t)INT64_C(1));
      int64_t t8 = tr_map_set(tr_own((int64_t)&v1), t5, t7);
      tr_drop(t5);
      tr_drop(v2);
    }
    tr_drop(h0);
    h0 = 0;
  }
  int64_t t9 = tr_list_new(0);
  tr_refs(t9, 1);
  v3 = t9;
  {
    int64_t t10 = tr_map_keys(v1);
    h1 = t10;
    int64_t t11 = 0;
    for (; t11 < tr_list_len(h1); t11++) {
      int64_t t12 = tr_list_get(h1, t11);
      v4 = t12;
      int64_t t13 = tr_retain(v4);
      int64_t t14 = tr_map_get(v1, v4);
      int64_t t15 = tr_alloc(2, UINT64_C(1));
      ((int64_t *)t15)[0] = t13;
      ((int64_t *)t15)[1] = t14;
      int64_t t16 = tr_push(tr_own((int64_t)&v3), t15);
      tr_drop(t15);
      tr_drop(v4);
    }
    tr_drop(h1);
    h1 = 0;
  }
  int64_t t17 = tr_sort_by(tr_own((int64_t)&v3), (int64_t)&tn_f234);
  res = v3;
  tr_drop(h1);
  tr_drop(h0);
  tr_drop(v1);
  goto out;
  tr_drop(h1);
  tr_drop(v3);
  tr_drop(h0);
  tr_drop(v1);
out:
  return res;
}
// form_body
static int64_t tn_f236(int64_t v0) {
  int64_t v1 = 0;
  int64_t v2 = 0;
  int64_t h0 = 0;
  int64_t res = 0;
  int64_t t1 = tr_list_new(0);
  tr_refs(t1, 1);
  v1 = t1;
  {
    int64_t t2 = tr_retain(v0);
    h0 = t2;
    int64_t t3 = 0;
    for (; t3 < tr_list_len(h0); t3++) {
      int64_t t4 = tr_list_get(h0, t3);
      v2 = t4;
      int64_t t5 = tr_retain(((int64_t *)v2)[0]);
      int64_t t6 = tn_f223(t5);
      tr_drop(t5);
      int64_t t7 = tr_text_concat(t6, (int64_t)&s236_1.len);
      tr_drop(t6);
      int64_t t8 = tr_retain(((int64_t *)v2)[1]);
      int64_t t9 = tn_f223(t8);
      tr_drop(t8);
      int64_t t10 = tr_text_concat(t7, t9);
      tr_drop(t7);
      tr_drop(t9);
      int64_t t11 = tr_push(tr_own((int64_t)&v1), t10);
      tr_drop(t10);
      tr_drop(v2);
    }
    tr_drop(h0);
    h0 = 0;
  }
  int64_t t12 = tr_join(v1, (int64_t)&s236_2.len);
  res = t12;
  tr_drop(h0);
  tr_drop(v1);
  goto out;
  tr_drop(h0);
  tr_drop(v1);
out:
  return res;
}
void *tr_fn_table[] = { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, (void *)tn_f221, 0, (void *)tn_f223, 0, 0, 0, 0, 0, (void *)tn_f229, (void *)tn_f230, (void *)tn_f231, (void *)tn_f232, (void *)tn_f233, (void *)tn_f234, (void *)tn_f235, (void *)tn_f236, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
int64_t tern_export_230(int64_t a0) { return tn_f230(a0); }
int64_t tern_export_231(int64_t a0) { return tn_f231(a0); }
int64_t tern_export_232(int64_t a0) { return tn_f232(a0); }
int64_t tern_export_233(int64_t a0, int64_t a1, int64_t a2, int64_t a3, int64_t a4, int64_t a5, int64_t a6) { return tn_f233(a0, a1, a2, a3, a4, a5, a6); }
int64_t tern_export_235(int64_t a0) { return tn_f235(a0); }
int64_t tern_export_236(int64_t a0) { return tn_f236(a0); }
