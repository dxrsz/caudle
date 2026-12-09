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
 * Memory is never freed in this MVP.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef TR_STATIC
#define API static
#else
#define API __attribute__((visibility("default")))
/* Development builds only: the table of compiled functions by definition id
 * (null when a definition is being interpreted) and the way back into the
 * interpreter. */
API void **tr_slots;
API int64_t (*tr_host)(int64_t id, int64_t *argv, int64_t argc);
#endif

typedef struct { int64_t len; char d[]; } tr_text;
typedef struct { int64_t len, cap; int64_t *d; } tr_list;

static void tr_die(const char *msg) {
  fflush(stdout);
  fprintf(stderr, "fault: %s\n", msg);
  exit(2);
}

static void *tr_mem(size_t n) {
  void *p = malloc(n ? n : 1);
  if (!p) tr_die("out of memory");
  return p;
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

API int64_t tr_alloc(int64_t words) { return (int64_t)tr_mem((size_t)words * 8); }

API int64_t tr_list_new(int64_t cap) {
  tr_list *l = tr_mem(sizeof(tr_list));
  l->len = 0;
  l->cap = cap < 4 ? 4 : cap;
  l->d = tr_mem((size_t)l->cap * 8);
  return (int64_t)l;
}

API int64_t tr_list_len(int64_t l) { return ((tr_list *)l)->len; }

static void tr_range(int64_t i, int64_t len) {
  char buf[96];
  snprintf(buf, sizeof buf, "list index %lld is out of range (length %lld)", (long long)i, (long long)len);
  tr_die(buf);
}

API int64_t tr_list_get(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return l->d[i];
}

API int64_t tr_list_set(int64_t lw, int64_t i, int64_t v) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  l->d[i] = v;
  return 0;
}

API int64_t tr_push(int64_t lw, int64_t v) {
  tr_list *l = (tr_list *)lw;
  if (l->len == l->cap) {
    l->cap *= 2;
    l->d = realloc(l->d, (size_t)l->cap * 8);
    if (!l->d) tr_die("out of memory");
  }
  l->d[l->len++] = v;
  return 0;
}

API int64_t tr_pop(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  if (l->len == 0) tr_die("pop from an empty list");
  return l->d[--l->len];
}

API int64_t tr_text_new(int64_t bytes, int64_t len) {
  tr_text *t = tr_mem(sizeof(tr_text) + (size_t)len);
  t->len = len;
  memcpy(t->d, (const char *)bytes, (size_t)len);
  return (int64_t)t;
}

API int64_t tr_text_len(int64_t t) { return ((tr_text *)t)->len; }

API int64_t tr_text_concat(int64_t aw, int64_t bw) {
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  tr_text *t = tr_mem(sizeof(tr_text) + (size_t)(a->len + b->len));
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
  char buf[32];
  int len = snprintf(buf, sizeof buf, "%lld", (long long)n);
  return tr_text_new((int64_t)buf, len);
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

/* All lines of standard input, without line ends. */
API int64_t tr_input(void) {
  int64_t out = tr_list_new(16);
  size_t cap = 256, len = 0;
  char *buf = tr_mem(cap);
  int c;
  while ((c = getchar()) != EOF) {
    if (c == '\n') {
      if (len && buf[len - 1] == '\r') len--;
      tr_push(out, tr_text_new((int64_t)buf, (int64_t)len));
      len = 0;
      continue;
    }
    if (len == cap) {
      cap *= 2;
      buf = realloc(buf, cap);
      if (!buf) tr_die("out of memory");
    }
    buf[len++] = (char)c;
  }
  if (len) tr_push(out, tr_text_new((int64_t)buf, (int64_t)len));
  return out;
}

API int64_t tr_fault(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  fflush(stdout);
  fprintf(stderr, "fault: %.*s\n", (int)t->len, t->d);
  exit(2);
  return 0;
}
