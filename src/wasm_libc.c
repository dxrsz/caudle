/* The few C library functions the Caudle runtime uses, for WebAssembly, where
 * there is no C library. This text is placed ahead of rt.c in the one C file
 * a `caudle build --wasm` compiles.
 *
 * Memory, output, float formatting and a little maths are provided by the
 * host: Rust functions in the generated caudle_app.rs. Memory comes from an
 * arena there that is emptied after each call into Caudle, so `free` does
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
