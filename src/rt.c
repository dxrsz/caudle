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

static void tr_die(const char *msg) {
  fflush(stdout);
  fprintf(stderr, "fault: %s\n", msg);
#ifndef TR_STATIC
  if (tr_where) tr_where(tr_at);
#endif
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
  char *msg = tr_mem((size_t)t->len + 1);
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
  int64_t out = tr_list_new(8), start = 0, i = 0;
  while (i + s->len <= t->len) {
    if (memcmp(t->d + i, s->d, (size_t)s->len) == 0) {
      tr_push(out, tr_text_new((int64_t)(t->d + start), i - start));
      i += s->len;
      start = i;
    } else {
      i++;
    }
  }
  tr_push(out, tr_text_new((int64_t)(t->d + start), t->len - start));
  return out;
}

static int tr_blank(char c) { return c == ' ' || c == '\t' || c == '\r' || c == '\n'; }

API int64_t tr_fields(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t out = tr_list_new(8), i = 0;
  while (i < t->len) {
    while (i < t->len && tr_blank(t->d[i])) i++;
    int64_t start = i;
    while (i < t->len && !tr_blank(t->d[i])) i++;
    if (i > start) tr_push(out, tr_text_new((int64_t)(t->d + start), i - start));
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

API int64_t tr_join(int64_t lw, int64_t sw) {
  tr_list *l = (tr_list *)lw;
  tr_text *s = (tr_text *)sw;
  int64_t total = 0;
  for (int64_t i = 0; i < l->len; i++) total += ((tr_text *)l->d[i])->len + (i ? s->len : 0);
  tr_text *t = tr_mem(sizeof(tr_text) + (size_t)total);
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
  tr_push(lw, 0);
  memmove(l->d + i + 1, l->d + i, (size_t)(l->len - 1 - i) * 8);
  l->d[i] = v;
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
  int64_t *tmp = tr_mem((size_t)l->len * 8);
  for (int64_t i = 0; i < l->len; i++) o->d[i] = i;
  o->len = l->len;
  tr_msort(o->d, tmp, l->len, l->d, text);
  free(tmp);
  return out;
}
API int64_t tr_order_ints(int64_t l) { return tr_order(l, 0); }
API int64_t tr_order_texts(int64_t l) { return tr_order(l, 1); }

static int64_t tr_sort(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw, *o = (tr_list *)tr_order(lw, text);
  for (int64_t i = 0; i < l->len; i++) o->d[i] = l->d[o->d[i]];
  memcpy(l->d, o->d, (size_t)l->len * 8);
  return 0;
}
API int64_t tr_sort_ints(int64_t l) { return tr_sort(l, 0); }
API int64_t tr_sort_texts(int64_t l) { return tr_sort(l, 1); }

/* ---- maps: hash table that remembers insertion order ---- */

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

API int64_t tr_map_new(int64_t text) {
  tr_map *m = tr_mem(sizeof(tr_map));
  m->text = text;
  m->len = m->used = 0;
  m->cap = 8;
  m->e = tr_mem((size_t)m->cap * sizeof(tr_ent));
  m->slots = 16;
  m->idx = calloc((size_t)m->slots, 8);
  if (!m->idx) tr_die("out of memory");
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
  for (uint64_t s = h & (uint64_t)(m->slots - 1);; s = (s + 1) & (uint64_t)(m->slots - 1)) {
    int64_t at = m->idx[s];
    if (at == 0) return -1;
    const tr_ent *e = &m->e[at - 1];
    if (e->live && e->hash == h && (m->text ? tr_text_eq(e->key, k) : e->key == k)) return at - 1;
  }
}

static void tr_map_place(tr_map *m, int64_t pos) {
  uint64_t s = m->e[pos].hash & (uint64_t)(m->slots - 1);
  while (m->idx[s]) s = (s + 1) & (uint64_t)(m->slots - 1);
  m->idx[s] = pos + 1;
}

API int64_t tr_map_set(int64_t mw, int64_t k, int64_t v) {
  tr_map *m = (tr_map *)mw;
  uint64_t h = tr_hash(m, k);
  int64_t at = tr_map_find(m, k, h);
  if (at >= 0) {
    m->e[at].val = v;
    return 0;
  }
  if (m->used == m->cap || (m->used + 1) * 2 > m->slots) {
    /* Rebuild without the removed entries, growing if still crowded. */
    int64_t n = 0;
    for (int64_t i = 0; i < m->used; i++)
      if (m->e[i].live) m->e[n++] = m->e[i];
    m->used = n;
    while (m->cap < (n + 1) * 2) m->cap *= 2;
    m->e = realloc(m->e, (size_t)m->cap * sizeof(tr_ent));
    while (m->slots < m->cap * 2) m->slots *= 2;
    free(m->idx);
    m->idx = calloc((size_t)m->slots, 8);
    if (!m->e || !m->idx) tr_die("out of memory");
    for (int64_t i = 0; i < n; i++) tr_map_place(m, i);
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
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  return at < 0 ? d : m->e[at].val;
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
  return m->e[at].val;
}

API int64_t tr_map_remove(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  if (at >= 0) {
    m->e[at].live = 0;
    m->len--;
  }
  return 0;
}

API int64_t tr_map_len(int64_t mw) { return ((tr_map *)mw)->len; }

/* Keys in the order they were first added. */
API int64_t tr_map_keys(int64_t mw) {
  tr_map *m = (tr_map *)mw;
  int64_t out = tr_list_new(m->len);
  for (int64_t i = 0; i < m->used; i++)
    if (m->e[i].live) tr_push(out, m->e[i].key);
  return out;
}

/* Pieces of t separated by any byte of seps, with no empty pieces. */
API int64_t tr_fields_on(int64_t tw, int64_t sw) {
  tr_text *t = (tr_text *)tw, *s = (tr_text *)sw;
  int64_t out = tr_list_new(8), i = 0;
  while (i < t->len) {
    while (i < t->len && memchr(s->d, t->d[i], (size_t)s->len)) i++;
    int64_t start = i;
    while (i < t->len && !memchr(s->d, t->d[i], (size_t)s->len)) i++;
    if (i > start) tr_push(out, tr_text_new((int64_t)(t->d + start), i - start));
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
  tr_msort_by(v, v + n, n, (tr_before_fn)before);
  if (l->len != n) tr_die("sort_by: the list changed length while it was being sorted");
  memcpy(l->d, v, (size_t)n * 8);
  free(v);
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
  if (t->len >= width) return tw;
  tr_text *o = tr_mem(sizeof(tr_text) + (size_t)width);
  o->len = width;
  memset(o->d, f->d[0], (size_t)(width - t->len));
  memcpy(o->d + (width - t->len), t->d, (size_t)t->len);
  return (int64_t)o;
}

/* The longest runs of ASCII letters. */
API int64_t tr_words(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t out = tr_list_new(8), i = 0;
  while (i < t->len) {
    while (i < t->len && !tr_is_alpha((unsigned char)t->d[i])) i++;
    int64_t start = i;
    while (i < t->len && tr_is_alpha((unsigned char)t->d[i])) i++;
    if (i > start) tr_push(out, tr_text_new((int64_t)(t->d + start), i - start));
  }
  return out;
}
