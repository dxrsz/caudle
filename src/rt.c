/* The Caudle runtime.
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
#include <stdint.h>
/* A large program is compiled in parts, this file once in each: what the
 * runtime keeps between calls is defined in part 0 and is the same thing
 * in every part. (Its functions are each part's own copies.) */
#if defined(TR_PARTS) && TR_PIECE != 0
#define TR_OWN extern __attribute__((visibility("hidden")))
#define TR_IS(...)
#elif defined(TR_PARTS)
#define TR_OWN __attribute__((visibility("hidden")))
#define TR_IS(...) = __VA_ARGS__
#else
#define TR_OWN static
#define TR_IS(...) = __VA_ARGS__
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef TR_STATIC
/* TR_EXTERN: a linked Rust library calls into the runtime, so its functions
 * must be visible to the linker. */
#if defined(TR_EXTERN) && defined(TR_PARTS) && TR_PIECE != 0
/* (Of a program in parts, the Rust library calls part 0's; the other
 * parts have copies of their own, as they do without Rust.) */
#define API static
#define HOT static
#elif defined(TR_EXTERN)
#define API
#define HOT
#else
#define API static
/* The few functions nearly every line of a program goes through: put into
 * the code that calls them. */
#ifdef __wasm__
#define HOT static
#else
#define HOT static inline __attribute__((always_inline))
#endif
#endif
#else
#define API __attribute__((visibility("default")))
#define HOT API
/* Development builds only: the table of compiled functions by definition id
 * (null when a definition is being interpreted) and the way back into the
 * interpreter. */
API void **tr_slots;
API int64_t (*tr_host)(int64_t id, int64_t *argv, int64_t argc);
/* Where execution is (definition id and line, packed), kept current by the
 * interpreter and development code, and a host function that prints it. */
API int64_t tr_at;
API void (*tr_where)(int64_t at);
/* Called before the program ends by `exit` or a fault. */
API void (*tr_ending)(void);
#endif
#ifdef TR_PROFILE
/* A built program made by `caudle run --lines`: it keeps the position as
 * development code does, and writes its counts out as it ends. */
TR_OWN volatile int64_t tr_at;
#endif
#if !defined(TR_STATIC) || defined(TR_PROFILE)
/* `caudle run --lines`: for each line, how many blocks were made on it and
 * how often a timer found the program there. */
#define TR_LINES 1
API int64_t tr_lines;
#define TR_LINE_SLOTS (1 << 15)
typedef struct { int64_t at; uint64_t n; } tr_line;
TR_OWN tr_line tr_line_blocks[TR_LINE_SLOTS], tr_line_ticks[TR_LINE_SLOTS], tr_line_copied[TR_LINE_SLOTS];
static void tr_line_add(tr_line *tab, int64_t at, uint64_t n) {
  if (!at) return;
  uint64_t i = ((uint64_t)at * UINT64_C(0x9E3779B97F4A7C15)) >> 49;
  for (int tries = 0; tries < TR_LINE_SLOTS; tries++, i = (i + 1) & (TR_LINE_SLOTS - 1)) {
    if (tab[i].at == at || !tab[i].at) {
      tab[i].at = at;
      tab[i].n += n;
      return;
    }
  }
}
static void tr_line_hit(tr_line *tab, int64_t at) { tr_line_add(tab, at, 1); }
static uint64_t tr_line_take(tr_line *tab, int64_t at) {
  for (int j = 0; j < TR_LINE_SLOTS; j++) {
    if (tab[j].at == at) {
      uint64_t n = tab[j].n;
      tab[j].n = 0;
      return n;
    }
  }
  return 0;
}
#endif

typedef struct { int64_t len; char d[]; } tr_text;
/* (`off`: items taken from the front of a list are stepped over, not moved
 * down: how far `d` now is into its block.) */
typedef struct { int64_t len, cap; int64_t *d; int64_t off; } tr_list;

TR_OWN int tr_dying_of_fault;
static void tr_job_stop(const char *msg, int code);
#if defined(TR_STATIC) && defined(__APPLE__)
#include <dlfcn.h>
#include <execinfo.h>
/* A built program keeps no note of the line it is on, which would cost it
 * speed. What it can say of a fault is which functions it was in, from
 * the names the program's own code has: `caudle_<name>_<id>`. (A function
 * put in line where it is called shows as its caller.) */
static void tr_fault_place(void) {
  void *pcs[64];
  int n = backtrace(pcs, 64), said = 0;
  for (int i = 0; i < n && said < 6; i++) {
    Dl_info info;
    if (!dladdr(pcs[i], &info) || !info.dli_sname || strncmp(info.dli_sname, "caudle_", 7) != 0) continue;
    char name[200];
    size_t len = strlen(info.dli_sname + 7), k = 0;
    const char *from = info.dli_sname + 7;
    while (len && from[len - 1] >= '0' && from[len - 1] <= '9') len--;
    if (len) len--;
    for (size_t j = 0; j < len && k + 2 < sizeof name; j++) {
      if (from[j] == '_' && j + 1 < len && from[j + 1] == '_') {
        name[k++] = ':';
        name[k++] = ':';
        j++;
      } else name[k++] = from[j];
    }
    name[k] = 0;
    fprintf(stderr, said ? ", called from %s" : "  at %s (or a small function it calls)", name);
    said++;
  }
  if (said) fprintf(stderr, "; `caudle run` gives the line\n");
}
#else
static void tr_fault_place(void) {}
#endif
static void tr_die(const char *msg) {
  tr_job_stop(msg, 2);
  tr_dying_of_fault = 1;
  fflush(stdout);
  fprintf(stderr, "fault: %s\n", msg);
#ifndef TR_STATIC
  if (tr_where) tr_where(tr_at);
  if (tr_ending) tr_ending();
#else
  tr_fault_place();
#endif
  exit(2);
}

#ifndef __wasm__
/* Running out of stack arrives as a signal, not as something the program can
 * test for. Without this the process would die with whatever it had printed
 * still unwritten and no word of explanation. The handler runs on its own
 * small stack, since the usual one is the thing that is full. */
#include <signal.h>
#include <unistd.h>
#ifdef TR_LINES
#include <pthread.h>
/* A thread of its own looks, every millisecond, at where the program is.
 * (A timer's signal would do, but it arrives only when the program next
 * enters the kernel, which charges the lines that touch new memory.) */
TR_OWN pthread_t tr_line_thread;
TR_OWN volatile int tr_line_stop;
static void *tr_line_watch(void *arg) {
  (void)arg;
  while (!tr_line_stop) {
    usleep(1000);
    tr_line_hit(tr_line_ticks, *(volatile int64_t *)&tr_at);
  }
  return 0;
}
API void tr_lines_start(void) {
  tr_lines = 1;
  tr_line_stop = 0;
  pthread_create(&tr_line_thread, 0, tr_line_watch, 0);
}
/* Stops looking and hands over each line's counts. */
API void tr_lines_dump(void (*f)(int64_t at, int64_t blocks, int64_t ticks, int64_t copied)) {
  tr_line_stop = 1;
  pthread_join(tr_line_thread, 0);
  tr_lines = 0;
  tr_line *tabs[3] = {tr_line_blocks, tr_line_ticks, tr_line_copied};
  for (int t = 0; t < 3; t++) {
    for (int i = 0; i < TR_LINE_SLOTS; i++) {
      int64_t at = tabs[t][i].at;
      if (!at || !tabs[t][i].n) continue;
      uint64_t blocks = tr_line_take(tr_line_blocks, at), ticks = tr_line_take(tr_line_ticks, at);
      f(at, (int64_t)blocks, (int64_t)ticks, (int64_t)tr_line_take(tr_line_copied, at));
    }
  }
}
#ifdef TR_PROFILE
TR_OWN FILE *tr_profile_file;
static void tr_profile_line(int64_t at, int64_t blocks, int64_t ticks, int64_t copied) {
  fprintf(tr_profile_file, "%lld %lld %lld %lld\n", (long long)at, (long long)blocks, (long long)ticks, (long long)copied);
}
static void tr_profile_out(void) {
  const char *to = getenv("CAUDLE_LINES_OUT");
  if (!to || !(tr_profile_file = fopen(to, "w"))) return;
  tr_lines_dump(tr_profile_line);
  fclose(tr_profile_file);
}
#endif
#endif
static void tr_crashed(int sig) {
  static const char msg[] = "fault: recursion is too deep: the stack is full (or the program crashed)\n";
  (void)sig;
  fflush(stdout);
  if (write(2, msg, sizeof msg - 1)) {}
  _exit(2);
}
/* (Once, in a program compiled in parts.) */
#if !defined(TR_PARTS) || TR_PIECE == 0
__attribute__((constructor))
#endif
static void tr_watch_stack(void) {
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
 * CAUDLE_RC_CHECK=1 never reuses a freed block and stops the program if one is
 * touched again. CAUDLE_RC_STATS=1 reports at exit how many blocks were made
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
/* (A list that holds its items' fields says which fields are references in
 * the top bits of `mask`, over its size: see tr_wide_new.) */
#define TR_SIZE_BITS ((UINT64_C(1) << 48) - 1)
#define TR_WM(w) (TR_H(w)->mask >> 48)
#define TR_FOREVER UINT32_MAX
#define TR_H(w) ((tr_head *)((char *)(w) - TR_HEAD))
/* Which references a list or map holds (tr_head.refs). */
#define TR_ITEMS 1
#define TR_KEYS 1
#define TR_VALUES 2

/* ---- threads ----
 *
 * `par_run` runs jobs on worker threads (in a built program; anywhere else
 * one after another, with the same results). What a thread keeps for
 * itself is in a tr_thread: its freed blocks, its counts, its contexts,
 * where its output goes. The first thread uses tr_main_thread, reached
 * without asking which thread this is while no worker is running.
 *
 * A block is counted without atomics unless it is *shared*: marked, with
 * everything it refers to, when it is handed to another thread (the top bit
 * of its count, which TR_FOREVER has too). A shared block is never changed
 * where it is: its count is not 1, so whoever would change it copies it
 * first, and the copy is that thread's own. */
#define TR_CLASSES 64
typedef struct { int64_t set, v, ref, lent, frozen; } tr_ctx;
typedef struct { int64_t id, set, v, ref, frozen; } tr_saved;
struct tr_job;
typedef struct tr_thread {
  void *spare[TR_CLASSES];
  size_t made, freed, forevers, copies, copied;
  int64_t *dying;
  size_t ndying, cap_dying;
  int burying;
  tr_ctx **ctxs;
  size_t nctxs;
  tr_saved *ctx_stack;
  size_t nsaved, cap_saved;
  int64_t map_last;
  int in_task;          /* inside a job of par_run, on any thread */
  struct tr_job *job;   /* a worker's current job: where its output and its fault go */
  char pad[64];
} tr_thread;
TR_OWN tr_thread tr_main_thread;
#if defined(TR_STATIC) && !defined(TR_EXTERN) && !defined(TR_PROFILE) && !defined(__wasm__)
#define TR_THREADS
#include <pthread.h>
#include <setjmp.h>
TR_OWN int tr_par_active;
TR_OWN int tr_tasks_ever; /* a task was started: threads may be running from then on */
TR_OWN _Thread_local tr_thread *tr_me;
#define TR_T (__builtin_expect(!tr_par_active, 1) ? &tr_main_thread : tr_me)
#else
#define TR_T (&tr_main_thread)
#endif
/* ---- tasks by turns ----
 *
 * Where a program is not built whole (interpreted, or compiled a function
 * at a time), nothing is ready for two threads at once: not the
 * interpreter, not the counts on blocks. Tasks there are still threads,
 * each with its own stack, but one runs at a time: it gives its turn up
 * only where it would wait (for a channel, a task, a connection, the
 * clock). The same program gives the same results as built, except where
 * they depend on which task gets somewhere first. */
#if !defined(TR_THREADS) && !defined(__wasm__)
#define TR_TURNS
#include <pthread.h>
#include <errno.h>
#include <time.h>
/* The host (an interpreter) keeps what it knows of the running function
 * here while another task has the turn: what 0 saves, 1 puts back, 2
 * starts a thread whose stack ends at `floor`. */
API void (*tr_turn_host)(int64_t what, int64_t *buf, int64_t floor);
typedef struct {
  tr_ctx **ctxs;
  size_t nctxs;
  tr_saved *ctx_stack;
  size_t nsaved, cap_saved;
  int64_t map_last;
  int in_task;
  struct tr_job *job;
  int64_t at;
  uint64_t stuck_at; /* the news it was last counted as waiting for */
  int64_t host[16];
} tr_turn;
static pthread_mutex_t tr_turn_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t tr_turn_free = PTHREAD_COND_INITIALIZER;  /* the turn was given up */
static pthread_cond_t tr_turn_taken = PTHREAD_COND_INITIALIZER; /* someone took it */
static pthread_cond_t tr_turn_news = PTHREAD_COND_INITIALIZER;  /* something was sent, closed or ended */
static int tr_turns_on;         /* a task was started */
static int tr_turn_held;        /* a thread is running */
static int tr_turn_threads = 1; /* threads there are, the first included */
static int tr_turn_stuck;       /* of them, waiting with no limit for news */
static int tr_turn_wanting;     /* waiting for the turn */
static uint64_t tr_turn_no;
static uint64_t tr_turn_news_no = 1;
static tr_turn tr_turn_first;
static _Thread_local tr_turn *tr_turn_me;

/* Gives the turn up (the lock is held). */
static void tr_turn_put(void) {
  tr_turn *t = tr_turn_me;
  t->ctxs = tr_main_thread.ctxs;
  t->nctxs = tr_main_thread.nctxs;
  t->ctx_stack = tr_main_thread.ctx_stack;
  t->nsaved = tr_main_thread.nsaved;
  t->cap_saved = tr_main_thread.cap_saved;
  t->map_last = tr_main_thread.map_last;
  t->in_task = tr_main_thread.in_task;
  t->job = tr_main_thread.job;
#if !defined(TR_STATIC) || defined(TR_PROFILE)
  t->at = tr_at;
#endif
  if (tr_turn_host) tr_turn_host(0, t->host, 0);
  tr_turn_held = 0;
  pthread_cond_signal(&tr_turn_free);
}

/* Takes the turn when it is free (the lock is held). */
static void tr_turn_get(void) {
  tr_turn *t = tr_turn_me;
  tr_turn_wanting++;
  while (tr_turn_held) pthread_cond_wait(&tr_turn_free, &tr_turn_lock);
  tr_turn_wanting--;
  tr_turn_held = 1;
  tr_turn_no++;
  pthread_cond_broadcast(&tr_turn_taken);
  tr_main_thread.ctxs = t->ctxs;
  tr_main_thread.nctxs = t->nctxs;
  tr_main_thread.ctx_stack = t->ctx_stack;
  tr_main_thread.nsaved = t->nsaved;
  tr_main_thread.cap_saved = t->cap_saved;
  tr_main_thread.map_last = t->map_last;
  tr_main_thread.in_task = t->in_task;
  tr_main_thread.job = t->job;
#if !defined(TR_STATIC) || defined(TR_PROFILE)
  tr_at = t->at;
#endif
  if (tr_turn_host) tr_turn_host(1, t->host, 0);
}

/* Around a call into the system that may wait: others run meanwhile. */
static void tr_away(void) {
  if (!tr_turns_on) return;
  fflush(stdout);
  pthread_mutex_lock(&tr_turn_lock);
  tr_turn_put();
  pthread_mutex_unlock(&tr_turn_lock);
}
static void tr_back(void) {
  if (!tr_turns_on) return;
  pthread_mutex_lock(&tr_turn_lock);
  tr_turn_get();
  pthread_mutex_unlock(&tr_turn_lock);
}

/* Something others may be waiting for has happened (the lock is held):
 * every one waiting looks again, so none counts as stuck until it has. */
static void tr_turn_told(void) {
  tr_turn_news_no++;
  tr_turn_stuck = 0;
  pthread_cond_broadcast(&tr_turn_news);
}
static void tr_turn_tell(void) {
  if (!tr_turns_on) return;
  pthread_mutex_lock(&tr_turn_lock);
  tr_turn_told();
  pthread_mutex_unlock(&tr_turn_lock);
}

/* Lets the others that are ready run first. */
static void tr_turn_yield(void) {
  if (!tr_turns_on) return;
  pthread_mutex_lock(&tr_turn_lock);
  if (tr_turn_wanting) {
    uint64_t was = tr_turn_no;
    tr_turn_put();
    while (tr_turn_no == was) pthread_cond_wait(&tr_turn_taken, &tr_turn_lock);
    tr_turn_get();
  }
  pthread_mutex_unlock(&tr_turn_lock);
}

/* When `secs` from now is, for tr_turn_wait. */
static struct timespec tr_turn_until(double secs) {
  struct timespec until;
  clock_gettime(CLOCK_REALTIME, &until);
  if (!(secs > 0)) secs = 0;
  if (secs > 1e9) secs = 1e9;
  until.tv_sec += (time_t)secs;
  until.tv_nsec += (long)((secs - (double)(time_t)secs) * 1e9);
  if (until.tv_nsec >= 1000000000L) {
    until.tv_sec++;
    until.tv_nsec -= 1000000000L;
  }
  return until;
}

/* Waits for news, until a time if one is given: false once it has passed.
 * (The caller looks again at what it was waiting for.) Where every thread
 * waits with no limit, none can ever be told anything: a fault, `never`. */
static int tr_turn_wait(const struct timespec *until, const char *never) {
  if (!tr_turns_on) {
    if (!until) tr_die(never);
    /* (Nothing else runs, so nothing can come: the time is waited out.) */
    struct timespec now;
    clock_gettime(CLOCK_REALTIME, &now);
    double left = (double)(until->tv_sec - now.tv_sec) + (double)(until->tv_nsec - now.tv_nsec) / 1e9;
    if (left > 0) {
      fflush(stdout);
      struct timespec ts = { (time_t)left, (long)((left - (double)(time_t)left) * 1e9) };
      while (nanosleep(&ts, &ts) != 0 && errno == EINTR) {}
    }
    return 0;
  }
  fflush(stdout);
  pthread_mutex_lock(&tr_turn_lock);
  if (!until && tr_turn_me->stuck_at != tr_turn_news_no) {
    tr_turn_me->stuck_at = tr_turn_news_no;
    tr_turn_stuck++;
  }
  if (!until && tr_turn_stuck == tr_turn_threads) {
    pthread_mutex_unlock(&tr_turn_lock);
    tr_die(never);
  }
  tr_turn_put();
  int in_time = 1;
  if (until) in_time = pthread_cond_timedwait(&tr_turn_news, &tr_turn_lock, until) == 0;
  else pthread_cond_wait(&tr_turn_news, &tr_turn_lock);
  tr_turn_get();
  pthread_mutex_unlock(&tr_turn_lock);
  return in_time;
}
#else
#define tr_away() ((void)0)
#define tr_back() ((void)0)
#define tr_turn_tell() ((void)0)
#define tr_turn_yield() ((void)0)
#endif
#define tr_made (TR_T->made)
#define tr_freed (TR_T->freed)
#define tr_forevers (TR_T->forevers)
#define tr_copies (TR_T->copies)
#define tr_copied (TR_T->copied)
#define tr_spare (TR_T->spare)
#define tr_dying (TR_T->dying)
#define tr_ndying (TR_T->ndying)
#define tr_cap_dying (TR_T->cap_dying)
#define tr_burying (TR_T->burying)
#define tr_ctxs (TR_T->ctxs)
#define tr_nctxs (TR_T->nctxs)
#define tr_ctx_stack (TR_T->ctx_stack)
#define tr_nsaved (TR_T->nsaved)
#define tr_cap_saved (TR_T->cap_saved)
#define tr_map_last (TR_T->map_last)
#define TR_SHARED UINT32_C(0x80000000)
#define TR_RC(h) __atomic_load_n(&(h)->rc, __ATOMIC_RELAXED)
TR_OWN int tr_mem_ready, tr_check_asked;
/* The check of each use against a freed block: asked for by CAUDLE_RC_CHECK
 * where the program runs; in a built program, only one that was built with
 * it set, so that one built without pays nothing for the asking. */
#if defined(TR_STATIC) && !defined(TR_CHECKED)
#define tr_check 0
#else
#define tr_check tr_check_asked
#endif

/* What finished tasks made and freed, and the tasks still running. */
TR_OWN size_t tr_tasks_made, tr_tasks_freed, tr_tasks_forevers;
TR_OWN tr_thread **tr_live;
TR_OWN size_t tr_nlive, tr_cap_live;
static void tr_chans_empty(void);
static void tr_mem_report(void) {
  /* A program stopped by a fault frees nothing on its way out. */
  if (tr_dying_of_fault) return;
  /* (What was sent and never taken is let go, not counted as lost.) */
  if (!tr_nlive) tr_chans_empty();
  fflush(stdout); /* (after what the program printed, when both go to one place) */
  /* (Tasks still running as the program ends: what they hold is not counted
   * as lost, and the figures are as they stood.) */
  for (size_t i = 0; i < tr_nlive; i++) {
    tr_tasks_made += tr_live[i]->made;
    tr_tasks_freed += tr_live[i]->freed;
    tr_tasks_forevers += tr_live[i]->forevers;
  }
  size_t made = tr_made + tr_tasks_made;
  fprintf(stderr, "[rc] %zu blocks made, %zu never freed\n", made, made - tr_freed - tr_tasks_freed - tr_forevers - tr_tasks_forevers);
}

/* CAUDLE_COPY_STATS=1: how much was copied because a value about to be
 * changed was also held somewhere else. */
#define NOINLINE __attribute__((noinline))
TR_OWN int tr_map_whole; /* CAUDLE_MAP_WHOLE=1: a changed map is always copied whole */
static void tr_copy_report(void) {
  fflush(stdout);
  fprintf(stderr, "[copies] %zu values were copied before a change because something else held them too: %zu items in all (%.1f MB)\n",
          tr_copies, tr_copied, (double)tr_copied * 8 / 1e6);
}

/* Said unasked when the copying is most of what a program did: it does
 * not show in the source, and nothing else would say. */
static void tr_copy_note(void) {
  if (tr_copied < (size_t)50000000) return;
  fflush(stdout);
  fprintf(stderr, "[copies] note: %.0f MB was copied (%zu copies) because values about to be changed were held somewhere else too; `caudle run --lines` names the lines that did it (CAUDLE_COPY_STATS=0 turns this note off)\n",
          (double)tr_copied * 8 / 1e6, tr_copies);
}

#ifndef __wasm__
/* CAUDLE_TIME_LIMIT=N ends the program as a fault once it has run N
 * seconds (`caudle run --limit N` sets it): for a program that may not
 * end, run where nothing else would stop it. */
TR_OWN char tr_limit_msg[96];
static void tr_timed_out(int sig) {
  (void)sig;
  /* What was printed is kept, unless this arrived in the middle of a print. */
  if (ftrylockfile(stdout) == 0) {
    fflush(stdout);
    funlockfile(stdout);
  }
  ssize_t n = write(2, tr_limit_msg, strlen(tr_limit_msg));
  (void)n;
  _exit(2);
}
#endif

static void tr_mem_init(void) {
  tr_mem_ready = 1;
#ifndef __wasm__
  {
    const char *limit = getenv("CAUDLE_TIME_LIMIT");
    int secs = limit ? atoi(limit) : 0;
    if (secs > 0) {
      snprintf(tr_limit_msg, sizeof tr_limit_msg, "fault: the time limit of %d s has passed\n", secs);
      signal(SIGALRM, tr_timed_out);
      alarm((unsigned)secs);
    }
  }
  {
    const char *whole = getenv("CAUDLE_MAP_WHOLE");
    tr_map_whole = whole && *whole && strcmp(whole, "0") != 0;
  }
  if (getenv("CAUDLE_RC_CHECK")) {
    tr_check_asked = 1;
#if defined(TR_STATIC) && !defined(TR_CHECKED)
    fprintf(stderr, "[rc] CAUDLE_RC_CHECK: this program was built without the checks; build it with CAUDLE_RC_CHECK=1 set to have them\n");
#endif
  }
  if (getenv("CAUDLE_RC_STATS")) atexit(tr_mem_report);
  const char *copies = getenv("CAUDLE_COPY_STATS");
  if (copies && strcmp(copies, "0") != 0) atexit(tr_copy_report);
#ifndef TR_STATIC
  /* (A built program is someone's tool: it says nothing of its own on
   * stderr. `caudle run` of the same program gives the note.) */
  else if (!copies) atexit(tr_copy_note);
#endif
#endif
}

static void tr_misused(void) { tr_die("internal error: a value was used after it was freed"); }
#define TR_USE(w) do { if (tr_check && TR_H(w)->kind == TR_DEAD) tr_misused(); } while (0)

/* Small blocks that have been freed are kept, by size, and handed out again:
 * most allocations are small and short-lived. (Not in a page, where the
 * memory under these lists is emptied after each call.) */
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
#ifdef TR_LINES
  if (tr_lines) tr_line_hit(tr_line_blocks, tr_at);
#endif
  return (char *)h + TR_HEAD;
}

/* The payload size a block was made with. */
static size_t tr_size(const tr_head *h) {
  if (h->kind == TR_REC) return (size_t)h->words * 8;
  return h->mask & TR_SIZE_BITS;
}

/* Gives a block's memory back. What it refers to is the caller's business. */
static void tr_free_block(void *p) {
  tr_head *h = TR_H(p);
  size_t n = tr_size(h), c = tr_class(n);
  tr_freed++;
  if (tr_check) {
    /* (The start of it: a block of reserved room may be far larger than
     * anything ever touched.) */
    memset(p, 0xdd, n < 65536 ? n : 65536);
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

/* A value of an enum whose variants have at most one field is, where it is
 * stored (a list's item, a field, a map's value), one word. When the field
 * is a number that fits in 57 bits, the word is the value itself: the
 * number, the variant in six bits, and a 1 at the bottom, which no block's
 * address has. Otherwise it is a block of the variant and the field. Only
 * a program that is all compiled code makes such words: the interpreter
 * and linked Rust code look inside the blocks. */
#if defined(TR_STATIC) && !defined(TR_EXTERN)
#define TR_SMALL(w) ((w) & 1)
#else
#define TR_SMALL(w) 0
#endif
/* (A float whose last seven bits are zero, as those of most that people
 * write are, is kept the same way, marked by a bit after the variant: the
 * word is the float's own bits with the variant and the marks put in
 * those seven.) */
#define TR_SMALL_TAG(w) (((w) >> 1) & 31)
#define TR_SMALL_VAL(w) (((w) & 64) ? (int64_t)((uint64_t)(w) & ~UINT64_C(127)) : (int64_t)(w) >> 7)
#define TR_TAG(w) (TR_SMALL(w) ? TR_SMALL_TAG(w) : ((int64_t *)(w))[0])
#define TR_PART(w, i) (TR_SMALL(w) ? TR_SMALL_VAL(w) : ((int64_t *)(w))[i])

HOT int64_t tr_retain(int64_t w) {
  if (w && !TR_SMALL(w)) {
    tr_head *h = TR_H(w);
    uint32_t rc = TR_RC(h);
    if (__builtin_expect((int32_t)rc >= 0, 1)) {
      if (tr_check && h->kind == TR_DEAD) tr_misused();
      h->rc = rc + 1;
    } else if (rc != TR_FOREVER) {
      __atomic_fetch_add(&h->rc, 1, __ATOMIC_RELAXED);
    }
  }
  return w;
}

HOT int64_t tr_drop(int64_t w) {
  if (w && !TR_SMALL(w)) {
    tr_head *h = TR_H(w);
    uint32_t rc = TR_RC(h);
    if (__builtin_expect((int32_t)rc < 0, 0)) {
      /* Shared between threads: counted atomically. */
      if (rc != TR_FOREVER && __atomic_sub_fetch(&h->rc, 1, __ATOMIC_ACQ_REL) == TR_SHARED) {
        h->rc = 0;
        tr_dead(w);
      }
      return 0;
    }
    {
      if (tr_check && h->kind == TR_DEAD) tr_misused();
      if ((h->rc = rc - 1) == 0) {
#ifndef __wasm__
        /* (A small record that refers to nothing goes straight back on its list.) */
        if (h->kind == TR_REC && h->mask == 0 && h->words <= 16 && !tr_check) {
          size_t c = tr_class((size_t)h->words * 8);
          tr_freed++;
          *(void **)h = tr_spare[c];
          tr_spare[c] = h;
        } else
#endif
          tr_dead(w);
      }
    }
  }
  return 0;
}

/* The fields of one item of a list that holds them, or of a struct held as
 * its fields: a reference taken to, or given up for, each that is one. */
static inline void tr_wide_keep(const int64_t *p, uint64_t m) {
  for (int i = 0; m; i++, m >>= 1)
    if (m & 1) tr_retain(p[i]);
}
static inline void tr_wide_free(const int64_t *p, uint64_t m) {
  for (int i = 0; m; i++, m >>= 1)
    if (m & 1) tr_drop(p[i]);
}

/* For a value whose type a function with type parameters does not know:
 * `counted` says, at run time, whether it is a block. */
API int64_t tr_retain_if(int64_t w, int64_t counted) { return counted ? tr_retain(w) : w; }
API int64_t tr_drop_if(int64_t w, int64_t counted) { return counted ? tr_drop(w) : 0; }

/* Keeps a block for the life of the program: the text of a literal, which
 * the interpreter makes once and its syntax tree holds. */
static int tr_list_apart(int64_t w);

API int64_t tr_forever(int64_t w) {
  TR_H(w)->rc = TR_FOREVER;
  /* (A long list's items are a block of their own.) */
  tr_forevers += 1 + tr_list_apart(w);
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

/* The same for a block whose every word is about to be written. */
HOT int64_t tr_alloc_raw(int64_t words, int64_t mask) {
#ifndef __wasm__
  /* (Usually there is a freed block of the size to take.) */
  size_t c = tr_class((size_t)words * 8);
  if (c < TR_CLASSES && tr_spare[c]) {
    tr_head *h = tr_spare[c];
    tr_spare[c] = *(void **)h;
    h->rc = 1;
    h->kind = TR_REC;
    h->refs = 0;
    h->words = (uint16_t)words;
    h->mask = (uint64_t)mask;
    tr_made++;
#ifdef TR_LINES
    if (tr_lines) tr_line_hit(tr_line_blocks, tr_at);
#endif
    return (int64_t)((char *)h + TR_HEAD);
  }
#endif
  void *p = tr_new((size_t)words * 8, TR_REC, 0);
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
TR_OWN const struct { tr_head h; int64_t w[2]; } tr_unit[64] TR_IS({ { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 0, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 1, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 2, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 3, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 4, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 5, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 6, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 7, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 8, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 9, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 10, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 11, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 12, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 13, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 14, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 15, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 16, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 17, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 18, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 19, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 20, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 21, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 22, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 23, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 24, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 25, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 26, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 27, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 28, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 29, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 30, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 31, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 32, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 33, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 34, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 35, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 36, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 37, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 38, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 39, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 40, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 41, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 42, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 43, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 44, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 45, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 46, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 47, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 48, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 49, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 50, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 51, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 52, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 53, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 54, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 55, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 56, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 57, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 58, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 59, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 60, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 61, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 62, 0 } }, { { TR_FOREVER, TR_REC, 0, 2, 0 }, { 63, 0 } } });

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
  /* (Both masks set for a variant: its field is a float.) */
  int fl = (int)(((unit & refs) >> x.e) & 1);
  if (!fl && ((unit >> x.e) & 1)) return (int64_t)tr_unit[x.e].w;
#if defined(TR_STATIC) && !defined(TR_EXTERN)
  if (x.e < 32) {
    if (fl) {
      if (!(x.v & 127)) return (int64_t)((uint64_t)x.v | 64 | ((uint64_t)x.e << 1) | 1);
    } else if (!((refs >> x.e) & 1) && (int64_t)((uint64_t)x.v << 7) >> 7 == x.v) {
      return (int64_t)(((uint64_t)x.v << 7) | ((uint64_t)x.e << 1) | 1);
    }
  }
#endif
  int64_t *p = (int64_t *)tr_alloc(2, !fl && ((refs >> x.e) & 1) ? 2 : 0);
  p[0] = x.e;
  p[1] = x.v;
  return (int64_t)p;
}
static inline tr_en tr_en_un(int64_t w) {
  if (TR_SMALL(w)) return (tr_en){ TR_SMALL_TAG(w), TR_SMALL_VAL(w), 0 };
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

/* An entry: `w` is the key's hash, less its top three bits, above the
 * entry's state (0 for one removed). */
typedef struct { int64_t key, val; uint64_t w; } tr_ent;
#define TR_EL(e) ((int64_t)((e).w & 7))
#define TR_EH(e) ((e).w >> 3)
#define TR_ESET(e, s) ((e).w = ((e).w & ~UINT64_C(7)) | (uint64_t)(s))
typedef struct tr_map {
  int64_t text;   /* keys are text (1) or int (0) */
  int64_t len;    /* live entries */
  int64_t used;   /* entries in e, live or removed */
  int64_t cap;
  tr_ent *e;
  int64_t slots;  /* size of idx, a power of two */
  uint32_t *idx;  /* 0 = empty, else entry position + 1, and above it bits of the hash */
  struct tr_map *base; /* the map this one is changes to, or 0 (see below) */
} tr_map;

/* Frees one block whose count has reached zero, dropping what it refers to.
 * Those may reach zero in turn. Past a depth of 64 they wait on a list
 * instead, so that freeing a long chain does not recurse a long way. */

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
    if (h->words && TR_WM(w))
      for (int64_t i = 0; i < l->len; i++) tr_wide_free(l->d + i * h->words, TR_WM(w));
    if (l->d != (int64_t *)(l + 1)) tr_free_block(l->d - l->off);
  } else if (h->kind == TR_MAP) {
    tr_map *m = (tr_map *)w;
    if (h->refs)
      for (int64_t i = 0; i < m->used; i++)
        if (TR_EL(m->e[i])) {
          if (h->refs & TR_KEYS) tr_drop(m->e[i].key);
          if ((h->refs & TR_VALUES) && (TR_EL(m->e[i]) & 1)) tr_drop(m->e[i].val);
        }
    if (m->e != (tr_ent *)(m + 1)) tr_free_block(m->e);
    if (m->idx) tr_free_block(m->idx);
    if (m->base) tr_drop((int64_t)m->base);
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
    /* (One that holds its items' fields holds no reference.) */
    if (h->words) return w;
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
/* One cell per context, made when first set and never moved: a context that
 * code may change is reached by the address of its value. */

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
  if (tr_ctxs[id]->frozen) tr_die("a context was changed inside a parallel task that did not set it: a task sees contexts as they were when it began, and what it changed would be lost; set it with a `with` inside the task, or return the new value");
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
  s->frozen = c->frozen;
  c->frozen = 0;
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
  c->frozen = s->frozen;
  return 0;
}

/* Forgets every `with`. In a page, a call that faulted never ran its pops,
 * and the memory these tables were in has been taken back. */
#ifdef __wasm__
/* In a page everything a call made is freed when it ends, the constants it
 * made too: each is forgotten then, and made again by the call that next
 * uses it. (Past this many, a constant is made at every use.) */
static int64_t *tr_const_made[1024];
static int tr_const_count;
#endif
API int64_t tr_ctx_reset(void) {
#ifdef __wasm__
  for (int i = 0; i < tr_const_count; i++) *tr_const_made[i] = 0;
  tr_const_count = 0;
#endif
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

static int tr_list_apart(int64_t w) {
  return TR_H(w)->kind == TR_LIST && ((tr_list *)w)->d != tr_list_own((tr_list *)w);
}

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
  l->off = 0;
  return (int64_t)l;
}

/* A new list that will hold references. */
static int64_t tr_ref_list(int64_t cap) {
  int64_t l = tr_list_new(cap);
  TR_H(l)->refs = TR_ITEMS;
  return l;
}

HOT int64_t tr_list_len(int64_t l) {
  TR_USE(l);
  return ((tr_list *)l)->len;
}

static void tr_range(int64_t i, int64_t len) {
  char buf[96];
  snprintf(buf, sizeof buf, "list index %lld is out of range (length %lld)", (long long)i, (long long)len);
  tr_die(buf);
}

HOT int64_t tr_list_get(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return TR_H(lw)->refs ? tr_retain(l->d[i]) : l->d[i];
}

/* An item to read and no more: no reference is taken. For compiled code
 * reading through one of its own locals, which keeps the list alive. */
HOT int64_t tr_list_at(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return l->d[i];
}

HOT int64_t tr_list_set(int64_t lw, int64_t i, int64_t v) {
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
/* Moves a list whose front has been taken from back to the start of its
 * block, which gives the room back. */
static void tr_list_front(tr_list *l) {
  if (!l->off) return;
  memmove(l->d - l->off, l->d, (size_t)l->len * 8);
  l->d -= l->off;
  l->cap += l->off;
  l->off = 0;
}

static void tr_list_more(tr_list *l) {
  /* (A queue, pushed at one end and taken from the other, goes round in
   * the room it has.) */
  if (l->off >= l->len && l->off > 0) {
    tr_list_front(l);
    return;
  }
  tr_list_front(l);
  l->cap *= 2;
  if (l->d == tr_list_own(l)) {
    int64_t *d = tr_mem_bytes((size_t)l->cap * 8);
    memcpy(d, l->d, (size_t)l->len * 8);
    l->d = d;
  } else {
    l->d = tr_grow(l->d, (size_t)l->cap * 8);
  }
}

HOT int64_t tr_push_own(int64_t lw, int64_t v) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if (l->len == l->cap) tr_list_more(l);
  l->d[l->len++] = v;
  return 0;
}

/* An item of a list of numbers written: nothing to count. */
HOT int64_t tr_list_put(int64_t lw, int64_t i, int64_t v) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  l->d[i] = v;
  return 0;
}

HOT int64_t tr_push(int64_t lw, int64_t v) {
  if (TR_H(lw)->refs) tr_retain(v);
  return tr_push_own(lw, v);
}

HOT int64_t tr_pop(int64_t lw) {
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

API int64_t tr_text_len(int64_t t) { TR_USE(t); return ((tr_text *)t)->len; }

API int64_t tr_text_concat(int64_t aw, int64_t bw) {
  TR_USE(aw);
  TR_USE(bw);
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  tr_text *t = tr_mem_bytes(sizeof(tr_text) + (size_t)(a->len + b->len));
  t->len = a->len + b->len;
  memcpy(t->d, a->d, (size_t)a->len);
  memcpy(t->d + a->len, b->d, (size_t)b->len);
  return (int64_t)t;
}

/* `a = a + b` for a variable: takes over the variable's hold on `a` and
 * gives back what it should now hold. A text nothing else holds is added
 * to where it is, with room left for the next addition. */
API int64_t tr_text_append(int64_t aw, int64_t bw) {
  tr_text *a = (tr_text *)aw, *b = (tr_text *)bw;
  tr_head *h = TR_H(a);
  size_t need = sizeof(tr_text) + (size_t)(a->len + b->len);
  if (TR_RC(h) == 1 && a != b && h->kind == TR_RAW && tr_class(need) >= TR_CLASSES) {
    if (h->mask < need) {
      size_t room = need + need / 2;
      h = realloc(h, TR_HEAD + room);
      if (!h) tr_die("out of memory");
      h->mask = room;
      a = (tr_text *)((char *)h + TR_HEAD);
    }
    memcpy(a->d + a->len, b->d, (size_t)b->len);
    a->len += b->len;
    return (int64_t)a;
  }
  int64_t t = tr_text_concat(aw, bw);
  tr_drop(aw);
  return t;
}

API int64_t tr_text_eq(int64_t aw, int64_t bw) {
  TR_USE(aw);
  TR_USE(bw);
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

/* The text with these bytes, and the bytes of a text. */
API int64_t tr_from_bytes(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  char *buf = tr_mem_bytes((size_t)l->len + 1);
  for (int64_t i = 0; i < l->len; i++) {
    if (l->d[i] < 0 || l->d[i] > 255) {
      char msg[96];
      snprintf(msg, sizeof msg, "from_bytes needs values from 0 to 255: item %lld is %lld", (long long)i, (long long)l->d[i]);
      tr_die(msg);
    }
    buf[i] = (char)l->d[i];
  }
  int64_t t = tr_text_new((int64_t)buf, l->len);
  tr_free_block(buf);
  return t;
}

API int64_t tr_bytes(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  int64_t l = tr_list_new(t->len);
  tr_list *o = (tr_list *)l;
  for (int64_t i = 0; i < t->len; i++) o->d[i] = (unsigned char)t->d[i];
  o->len = t->len;
  return l;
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

/* Output. A worker's goes into its job, and is written when the jobs before
 * it have been: what a program prints does not depend on how it was run. */
static void tr_job_out(int err, const char *p, size_t n);
static inline void tr_out(const char *p, size_t n) {
#ifdef TR_THREADS
  if (TR_T->job) {
    tr_job_out(0, p, n);
    return;
  }
#endif
  fwrite(p, 1, n, stdout);
}

API int64_t tr_print_int(int64_t n) {
  char b[24];
  tr_out(b, (size_t)snprintf(b, sizeof b, "%lld\n", (long long)n));
  return 0;
}

API int64_t tr_print_text(int64_t tw) {
  TR_USE(tw);
  tr_text *t = (tr_text *)tw;
#ifdef TR_THREADS
  if (tr_tasks_ever && !TR_T->job) {
    /* (Whole, with tasks printing too.) */
    flockfile(stdout);
    fwrite(t->d, 1, (size_t)t->len, stdout);
    putc_unlocked('\n', stdout);
    funlockfile(stdout);
    return 0;
  }
#endif
  tr_out(t->d, (size_t)t->len);
  tr_out("\n", 1);
  return 0;
}

API int64_t tr_print_bool(int64_t b) {
  if (b) tr_out("true\n", 5); else tr_out("false\n", 6);
  return 0;
}

/* One byte of input. Not `getchar` where there is better: it takes a lock
 * for every byte. (A page has only `getchar`.) */
#ifdef __wasm__
/* (With one byte that can be looked at and put back, for `has_line`.) */
TR_OWN int tr_back TR_IS(-2);
static int tr_getc_back(void) {
  if (tr_back != -2) {
    int c = tr_back;
    tr_back = -2;
    return c;
  }
  return getchar();
}
#define TR_GETC() tr_getc_back()
#else
#define TR_GETC() getc_unlocked(stdin)
#endif

/* Standard input a line at a time: whether there is another, and the next
 * one, without its line end (as `input` gives them). */
static void tr_task_input(void) {
  if (TR_T->in_task) tr_die("standard input cannot be read inside a parallel task: read it first and give the task what it needs");
}

API int64_t tr_has_line(void) {
  tr_task_input();
  int c = TR_GETC();
  if (c == EOF) return 0;
#ifdef __wasm__
  tr_back = c;
#else
  ungetc(c, stdin);
#endif
  return 1;
}

TR_OWN char *tr_line_buf;
TR_OWN size_t tr_line_cap;
API int64_t tr_read_line(void) {
#define buf tr_line_buf
#define cap tr_line_cap
  size_t len = 0;
  tr_task_input();
  int c = TR_GETC();
  if (c == EOF) tr_die("read_line: there is no more input (ask `has_line()` first)");
  if (!buf) buf = malloc(cap = 256);
  for (; c != EOF && c != '\n'; c = TR_GETC()) {
    if (len == cap) buf = realloc(buf, cap *= 2);
    buf[len++] = (char)c;
  }
  if (len && c == '\n' && buf[len - 1] == '\r') len--;
  return tr_text_new((int64_t)buf, (int64_t)len);
#undef buf
#undef cap
}

/* A text on standard output, with nothing added. */
API int64_t tr_write(int64_t tw) {
  TR_USE(tw);
  tr_text *t = (tr_text *)tw;
  tr_out(t->d, (size_t)t->len);
  return 0;
}

/* All lines of standard input, without line ends. */
API int64_t tr_input(void) {
  tr_task_input();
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

/* Two tuples of ints, bools, texts and such tuples, part by part: the first
 * parts that differ decide. (The checker lets nothing else come here.) */
API int64_t tr_cmp(int64_t aw, int64_t bw) {
  const tr_head *h = TR_H(aw);
  const int64_t *a = (const int64_t *)aw, *b = (const int64_t *)bw;
  TR_USE(aw);
  TR_USE(bw);
  for (int i = 0; i < (int)h->words; i++) {
    if (i < 64 && ((h->mask >> i) & 1)) {
      int64_t c = TR_H(a[i])->kind == TR_RAW ? tr_text_cmp(a[i], b[i]) : tr_cmp(a[i], b[i]);
      if (c) return c;
    } else if (a[i] != b[i]) {
      return a[i] < b[i] ? -1 : 1;
    }
  }
  return 0;
}

/* Where `s` next occurs in `t` at or after `from`, or -1. The first byte is
 * looked for a stretch at a time, so a long text is searched quickly. */
static int64_t tr_seek(const tr_text *t, const tr_text *s, int64_t from) {
  if (from < 0) from = 0;
  if (s->len == 0) return from <= t->len ? from : -1;
  int64_t last = t->len - s->len;
  if (s->len == 1) {
    const char *p = from <= last ? memchr(t->d + from, s->d[0], (size_t)(last + 1 - from)) : 0;
    return p ? p - t->d : -1;
  }
  /* (By the first two bytes at once: a common first byte alone would stop
   * the fast scan every few bytes.) */
  uint16_t want;
  memcpy(&want, s->d, 2);
  const char *d = t->d;
  while (from <= last) {
    const char *p = memchr(d + from, s->d[0], (size_t)(last + 1 - from));
    if (!p) return -1;
    from = p - d;
    /* A run of near misses: step through it without the calls. */
    for (int miss = 0; from <= last; from++) {
      uint16_t got;
      memcpy(&got, d + from, 2);
      if (got == want) {
        if (memcmp(d + from, s->d, (size_t)s->len) == 0) return from;
      } else if (d[from] != s->d[0] && ++miss > 16) {
        break;
      }
    }
  }
  return -1;
}

API int64_t tr_split(int64_t tw, int64_t sw) {
  tr_text *t = (tr_text *)tw, *s = (tr_text *)sw;
  if (s->len == 0) tr_die("split: the separator is empty");
  int64_t out = tr_ref_list(8), start = 0, i;
  while ((i = tr_seek(t, s, start)) >= 0) {
    tr_push_own(out, tr_text_new((int64_t)(t->d + start), i - start));
    start = i + s->len;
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
  tr_text *s = (tr_text *)sw;
  return s->len == 0 ? 0 : tr_seek((tr_text *)tw, s, 0);
}

/* The same, looking only at or after byte `from` (below 0 counts as 0). */
API int64_t tr_find_from(int64_t tw, int64_t sw, int64_t from) {
  return tr_seek((tr_text *)tw, (tr_text *)sw, from);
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
  /* The first item of a long list: the list starts one further on. (So a
   * list used as a queue costs nothing per item taken.) */
  if (i == 0 && l->len > 16 && l->d != (int64_t *)(l + 1) && TR_H(lw)->words == 0) {
    l->d++;
    l->off++;
    l->cap--;
    l->len--;
    return v;
  }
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

/* Keeps a list's first `n` items, and its room for more. */
API int64_t tr_truncate(int64_t lw, int64_t n) {
  tr_list *l = (tr_list *)lw;
  if (n < 0 || n > l->len) {
    char msg[96];
    snprintf(msg, sizeof msg, "truncate: cannot keep %lld items of a list of %lld", (long long)n, (long long)l->len);
    tr_die(msg);
  }
  if (TR_H(lw)->refs)
    for (int64_t i = n; i < l->len; i++) tr_drop(l->d[i]);
  if (TR_H(lw)->words && TR_WM(lw))
    for (int64_t i = n; i < l->len; i++) tr_wide_free(l->d + i * TR_H(lw)->words, TR_WM(lw));
  l->len = n;
  return 0;
}

/* Makes room for `n` more items than the list has, at once. */
API int64_t tr_reserve(int64_t lw, int64_t n) {
  tr_list *l = (tr_list *)lw;
  if (n < 0 || n > (INT64_C(1) << 40)) tr_die("reserve: the room asked for is negative or too large");
  int64_t want = l->len + n;
  if (want <= l->cap) return 0;
  tr_list_front(l);
  if (want <= l->cap) return 0;
  /* (Stores of its own to share with a list this code may only read.) */
  if (l->d == tr_list_own(l)) {
    int64_t *d = tr_mem_bytes((size_t)want * 8);
    memcpy(d, l->d, (size_t)l->len * 8);
    l->d = d;
  } else {
    l->d = tr_grow(l->d, (size_t)want * 8);
  }
  l->cap = want;
  return 0;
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
/* (text 2: floats, smallest first; what is not a number comes last.) */
static int tr_before(int64_t a, int64_t b, int text) {
  if (text == 2) {
    double x, y;
    memcpy(&x, &a, 8);
    memcpy(&y, &b, 8);
    return x < y || (x == x && y != y);
  }
  return text ? tr_text_cmp(a, b) < 0 : a < b;
}

/* Numbers are sorted a byte at a time, lowest first, each pass keeping the
 * order of the one before (so equal keys stay in the order they came):
 * eight passes at most, and none for a byte that is the same in every key.
 * `p`, when given, is carried along with the keys. */
static void tr_radix(uint64_t *k, int64_t *p, int64_t n) {
  static _Thread_local size_t cnt[8][256];
  memset(cnt, 0, sizeof cnt);
  for (int64_t i = 0; i < n; i++) {
    uint64_t x = k[i];
    for (int b = 0; b < 8; b++) cnt[b][(x >> (8 * b)) & 255]++;
  }
  uint64_t *tk = tr_mem_bytes((size_t)n * 8), *src = k, *dst = tk;
  int64_t *tp = p ? tr_mem_bytes((size_t)n * 8) : 0, *ps = p, *pd = tp;
  for (int b = 0; b < 8; b++) {
    size_t *c = cnt[b], pos[256], at = 0;
    if (c[(src[0] >> (8 * b)) & 255] == (size_t)n) continue;
    for (int d = 0; d < 256; d++) {
      pos[d] = at;
      at += c[d];
    }
    if (p) {
      for (int64_t i = 0; i < n; i++) {
        size_t to = pos[(src[i] >> (8 * b)) & 255]++;
        dst[to] = src[i];
        pd[to] = ps[i];
      }
      int64_t *t = ps;
      ps = pd;
      pd = t;
    } else {
      for (int64_t i = 0; i < n; i++) dst[pos[(src[i] >> (8 * b)) & 255]++] = src[i];
    }
    uint64_t *t = src;
    src = dst;
    dst = t;
  }
  if (src != k) {
    memcpy(k, src, (size_t)n * 8);
    if (p) memcpy(p, ps, (size_t)n * 8);
  }
  tr_free_block(tk);
  if (tp) tr_free_block(tp);
}

/* The key a number is sorted by: its order as an unsigned number is the
 * order wanted. (Both zeros are one key; what is not a number is the last.) */
static uint64_t tr_sort_key(int64_t v, int text) {
  if (text == 2) {
    double x;
    memcpy(&x, &v, 8);
    if (x != x) return UINT64_MAX;
    if (x == 0) return UINT64_C(1) << 63;
    return v < 0 ? ~(uint64_t)v : (uint64_t)v ^ (UINT64_C(1) << 63);
  }
  return (uint64_t)v ^ (UINT64_C(1) << 63);
}

/* Texts are sorted as pairs: the first eight bytes as a number, which
 * settles most comparisons without going to the text, and the text (or,
 * for `order`, its position). A stable merge sort, on runs made by
 * insertion, with nothing merged where two runs are already in order. */
typedef struct { uint64_t pre; int64_t v; } tr_tpair;
static uint64_t tr_text_pre(int64_t w) {
  const tr_text *t = (const tr_text *)w;
  uint64_t x = 0;
  int64_t n = t->len < 8 ? t->len : 8;
  for (int64_t i = 0; i < n; i++) x |= (uint64_t)(unsigned char)t->d[i] << (56 - 8 * i);
  return x;
}
static inline int tr_tpair_before(const tr_tpair *a, const tr_tpair *b, const int64_t *vals) {
  if (a->pre != b->pre) return a->pre < b->pre;
  return vals ? tr_text_cmp(vals[a->v], vals[b->v]) < 0 : tr_text_cmp(a->v, b->v) < 0;
}
static void tr_tpair_sort(tr_tpair *v, int64_t n, const int64_t *vals) {
  enum { RUN = 16 };
  for (int64_t lo = 0; lo < n; lo += RUN) {
    int64_t hi = lo + RUN < n ? lo + RUN : n;
    for (int64_t i = lo + 1; i < hi; i++) {
      tr_tpair x = v[i];
      int64_t j = i;
      while (j > lo && tr_tpair_before(&x, &v[j - 1], vals)) {
        v[j] = v[j - 1];
        j--;
      }
      v[j] = x;
    }
  }
  if (n <= RUN) return;
  tr_tpair *tmp = tr_mem_bytes((size_t)n * sizeof(tr_tpair)), *src = v, *dst = tmp;
  for (int64_t w = RUN; w < n; w *= 2) {
    for (int64_t lo = 0; lo < n; lo += 2 * w) {
      int64_t mid = lo + w < n ? lo + w : n, hi = lo + 2 * w < n ? lo + 2 * w : n;
      if (mid == hi || !tr_tpair_before(&src[mid], &src[mid - 1], vals)) {
        memcpy(dst + lo, src + lo, (size_t)(hi - lo) * sizeof(tr_tpair));
        continue;
      }
      int64_t a = lo, b = mid, k = lo;
      while (a < mid && b < hi) dst[k++] = tr_tpair_before(&src[b], &src[a], vals) ? src[b++] : src[a++];
      while (a < mid) dst[k++] = src[a++];
      while (b < hi) dst[k++] = src[b++];
    }
    tr_tpair *t = src;
    src = dst;
    dst = t;
  }
  if (src != v) memcpy(v, src, (size_t)n * sizeof(tr_tpair));
  tr_free_block(tmp);
}

static int64_t tr_order(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw;
  int64_t n = l->len, out = tr_list_new(n);
  tr_list *o = (tr_list *)out;
  o->len = n;
  if (text == 1) {
    tr_tpair *v = tr_mem_bytes((size_t)(n ? n : 1) * sizeof(tr_tpair));
    for (int64_t i = 0; i < n; i++) v[i] = (tr_tpair){tr_text_pre(l->d[i]), i};
    tr_tpair_sort(v, n, l->d);
    for (int64_t i = 0; i < n; i++) o->d[i] = v[i].v;
    tr_free_block(v);
    return out;
  }
  for (int64_t i = 0; i < n; i++) o->d[i] = i;
  if (n < 2) return out;
  uint64_t *k = tr_mem_bytes((size_t)n * 8);
  for (int64_t i = 0; i < n; i++) k[i] = tr_sort_key(l->d[i], text);
  tr_radix(k, o->d, n);
  tr_free_block(k);
  return out;
}
API int64_t tr_order_ints(int64_t l) { return tr_order(l, 0); }
API int64_t tr_order_texts(int64_t l) { return tr_order(l, 1); }

static int64_t tr_sort(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw;
  int64_t n = l->len, *d = l->d;
  /* Nothing to do for what is in order already, which is common. */
  int64_t sorted = 1;
  for (int64_t i = 1; i < n && sorted; i++) sorted = !tr_before(d[i], d[i - 1], text);
  if (sorted) return 0;
  if (text == 1) {
    tr_tpair *v = tr_mem_bytes((size_t)n * sizeof(tr_tpair));
    for (int64_t i = 0; i < n; i++) v[i] = (tr_tpair){tr_text_pre(d[i]), d[i]};
    tr_tpair_sort(v, n, 0);
    for (int64_t i = 0; i < n; i++) d[i] = v[i].v;
    tr_free_block(v);
    return 0;
  }
  if (n <= 48) {
    for (int64_t i = 1; i < n; i++) {
      int64_t x = d[i], j = i;
      while (j > 0 && tr_before(x, d[j - 1], text)) {
        d[j] = d[j - 1];
        j--;
      }
      d[j] = x;
    }
    return 0;
  }
  if (text == 2) {
    uint64_t *k = tr_mem_bytes((size_t)n * 8);
    for (int64_t i = 0; i < n; i++) k[i] = tr_sort_key(d[i], 2);
    tr_radix(k, d, n);
    tr_free_block(k);
    return 0;
  }
  for (int64_t i = 0; i < n; i++) d[i] ^= INT64_MIN;
  tr_radix((uint64_t *)d, 0, n);
  for (int64_t i = 0; i < n; i++) d[i] ^= INT64_MIN;
  return 0;
}
API int64_t tr_sort_ints(int64_t l) { return tr_sort(l, 0); }
API int64_t tr_sort_texts(int64_t l) { return tr_sort(l, 1); }
API int64_t tr_sort_floats(int64_t l) { return tr_sort(l, 2); }
API int64_t tr_order_floats(int64_t l) { return tr_order(l, 2); }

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
  m->base = 0;
  return (int64_t)m;
}

static int tr_same(int64_t a, int64_t b);

/* A hash of a whole value, for a key that is a tuple, a struct, an enum, an
 * option or a list: two values that `tr_same` calls equal hash alike. (A
 * value kept in its word hashes as the two-word block it stands for.) */
#define TR_MIX(h, x) (((h) ^ (uint64_t)(x)) * 0x9e3779b97f4a7c15ull)
static uint64_t tr_hash_any(int64_t w, uint64_t h) {
  if (w == 0) return TR_MIX(h, 0x51);
  if (TR_SMALL(w)) {
    h = TR_MIX(h, TR_SMALL_TAG(w));
    h ^= h >> 29;
    return TR_MIX(h, TR_SMALL_VAL(w));
  }
  tr_head *hd = TR_H(w);
  switch (hd->kind) {
    case TR_RAW: {
      /* (A big: equal ones may be held differently, so all hash alike.) */
      if (hd->refs) return TR_MIX(h, 0x62);
      const tr_text *t = (const tr_text *)w;
      for (int64_t i = 0; i < t->len; i++) h = (h ^ (unsigned char)t->d[i]) * 0x100000001b3ull;
      return TR_MIX(h, t->len);
    }
    case TR_REC: {
      const int64_t *x = (const int64_t *)w;
      if (hd->mask == 0) {
        /* (Numbers alone, as a pair of coordinates is.) */
        for (int i = 0; i < (int)hd->words; i++) {
          h = TR_MIX(h, x[i]);
          h ^= h >> 29;
        }
        return h;
      }
      for (int i = 0; i < (int)hd->words; i++) {
        if (i < 64 && ((hd->mask >> i) & 1)) h = tr_hash_any(x[i], h);
        else h = TR_MIX(h, x[i]);
        h ^= h >> 29;
      }
      return h;
    }
    case TR_LIST: {
      const tr_list *l = (const tr_list *)w;
      int64_t n = hd->words ? l->len * hd->words : l->len;
      uint64_t wm = hd->words ? hd->mask >> 48 : 0;
      h = TR_MIX(h, l->len);
      for (int64_t i = 0; i < n; i++) {
        if (hd->words ? (int)((wm >> (i % hd->words)) & 1) : hd->refs) h = tr_hash_any(l->d[i], h);
        else h = TR_MIX(h, l->d[i]);
        h ^= h >> 29;
      }
      return h;
    }
    default:
      return h;
  }
}

static uint64_t tr_hash(const tr_map *m, int64_t k) {
  if (m->text == 3) {
    /* Made where the key's type was a type parameter, known then only to
     * be counted: the first key looked at says whether keys are texts. */
    ((tr_map *)m)->text = k && !TR_SMALL(k) && TR_H(k)->kind == TR_RAW && !TR_H(k)->refs ? 1 : 2;
  }
  if (m->text == 2) {
    uint64_t x = tr_hash_any(k, 0x243f6a8885a308d3ull);
    x ^= x >> 32;
    x *= 0xd6e8feb86659fd93ull;
    return x ^ (x >> 32);
  }
  if (!m->text) {
    /* Two multiplications, each with the high half folded into the low:
     * the table takes its slot from the low bits and its tag from the
     * high. (One is not enough: keys that differ only in their top
     * sixteen bits then differ nowhere in the low sixteen.) */
    uint64_t x = (uint64_t)k * 0x9e3779b97f4a7c15ull;
    x ^= x >> 32;
    x *= 0xd6e8feb86659fd93ull;
    return x ^ (x >> 32);
  }
  const tr_text *t = (const tr_text *)k;
  uint64_t h = 0xcbf29ce484222325ull;
  for (int64_t i = 0; i < t->len; i++) h = (h ^ (unsigned char)t->d[i]) * 0x100000001b3ull;
  return h;
}

/* Position of the live entry for k, or -1. */
static int64_t tr_map_find(const tr_map *m, int64_t k, uint64_t h) {
  h &= ~UINT64_C(0) >> 3;
  if (!m->idx) {
    for (int64_t i = 0; i < m->used; i++) {
      const tr_ent *e = &m->e[i];
      if (TR_EL(*e) && TR_EH(*e) == h && (!m->text ? e->key == k : m->text == 1 ? tr_text_eq(e->key, k) : (int64_t)tr_same(e->key, k))) return i;
    }
    return -1;
  }
  /* A slot holds the entry's position plus one, and above it the high half
   * of the entry's hash: an entry is looked at only when that matches. */
  uint32_t mask = (uint32_t)(m->slots - 1);
  uint32_t tag = (uint32_t)((h << 3) >> 32) & ~mask;
  for (uint32_t s = (uint32_t)h & mask;; s = (s + 1) & mask) {
    uint32_t at = m->idx[s];
    if (at == 0) return -1;
    if ((at & ~mask) != tag) continue;
    int64_t pos = (int64_t)(at & mask) - 1;
    const tr_ent *e = &m->e[pos];
    if (TR_EL(*e) && TR_EH(*e) == h && (!m->text ? e->key == k : m->text == 1 ? tr_text_eq(e->key, k) : (int64_t)tr_same(e->key, k))) return pos;
  }
}

/* ---- a map over another ----
 *
 * A long map that something else holds too is not copied when it is
 * changed. The changed map becomes a short one of its own entries, over the
 * old map (`base`), which stays as it is for whoever else holds it: an undo
 * list of whole states costs what changed between them, not a copy of the
 * map for each. A base is always a plain map, never one over another.
 *
 * An entry of a map over another is one of:
 *   TR_E_NEW   a key the base does not have
 *   TR_E_OVER  a key the base has, with another value (its place in the
 *              order is the base's)
 *   TR_E_GONE  a key the base has, removed (no value)
 *   TR_E_BACK  a key the base has, removed and added again (its place in
 *              the order is here)
 * and a plain map's are all TR_E_NEW. Those with a value are odd.
 *
 * Its own entries are copied when it is copied in its turn, so they are
 * kept few: past about three times the square root of the base's length the
 * map is made plain again (tr_map_flat). And when nothing else holds the
 * base any more, the entries are put into the base and it is taken over
 * (tr_map_absorb). */
#define TR_E_NEW 1
#define TR_E_GONE 2
#define TR_E_BACK 3
#define TR_E_OVER 5
#define TR_MAP_SHARE 128 /* shorter maps are copied whole */

/* Where the last key found was. `if has(m, k) { m[k] = m[k] + 1 }` asks for
 * the same key three times; the second and third find it here, without
 * hashing. Nothing has to forget this when a map changes: it is used only
 * if the entry there has a value and this very key (the same int, or the
 * same text block), which makes it the entry for the key whatever has
 * happened since. */

/* The address of the value for a key, in the map or the one under it, or 0. */
static inline int64_t *tr_map_val(const tr_map *m, int64_t k) {
  int64_t p = tr_map_last;
  if ((uint64_t)p < (uint64_t)m->used && (TR_EL(m->e[p]) & 1) && m->e[p].key == k) return &m->e[p].val;
  uint64_t h = tr_hash(m, k);
  p = tr_map_find(m, k, h);
  if (p >= 0) {
    if (!(TR_EL(m->e[p]) & 1)) return 0;
    tr_map_last = p;
    return &m->e[p].val;
  }
  if (m->base) {
    p = tr_map_find(m->base, k, h);
    if (p >= 0) return &m->base->e[p].val;
  }
  return 0;
}

static void tr_map_place(tr_map *m, int64_t pos) {
  if (!m->idx) return;
  uint32_t mask = (uint32_t)(m->slots - 1);
  uint32_t s = (uint32_t)TR_EH(m->e[pos]) & mask;
  while (m->idx[s]) s = (s + 1) & mask;
  m->idx[s] = (uint32_t)(pos + 1) | ((uint32_t)(m->e[pos].w >> 32) & ~mask);
}

/* Adds an entry at the end (the caller has counted the value's reference,
 * and keeps `len`). */
static inline void tr_map_add(tr_map *m, int refs, int64_t k, int64_t v, uint64_t h, int64_t state) {
  if (refs & TR_KEYS) tr_retain(k);
  if (m->used == m->cap || (m->idx && (m->used + 1) * 2 > m->slots)) {
    /* Rebuild without the removed entries, growing if still crowded. */
    int64_t n = 0;
    for (int64_t i = 0; i < m->used; i++)
      if (TR_EL(m->e[i])) m->e[n++] = m->e[i];
    m->used = n;
    /* (The table is made again below: let go of it before the entries
     * grow, not after, so the two are never both there with the new.) */
    int had = m->idx != 0;
    if (had) {
      tr_free_block(m->idx);
      m->idx = 0;
    }
    /* (More than three quarters still live: twice the room. With fewer,
     * the removed ones' room is enough for a while.) */
    if (n * 4 > m->cap * 3) {
      m->cap *= 2;
      if (m->e == (tr_ent *)(m + 1)) {
        tr_ent *e = tr_mem_bytes((size_t)m->cap * sizeof(tr_ent));
        memcpy(e, m->e, (size_t)n * sizeof(tr_ent));
        m->e = e;
      } else {
        m->e = tr_grow(m->e, (size_t)m->cap * sizeof(tr_ent));
      }
    }
    /* (Up to 16 entries are found by looking through them: no table.) */
    if (had || m->cap > 16) {
      if (m->slots == 0) m->slots = 16;
      while (m->slots < m->cap * 2) m->slots *= 2;
      if (m->slots > (INT64_C(1) << 31)) tr_die("a map cannot hold more than a thousand million entries");
      m->idx = tr_mem_bytes((size_t)m->slots * 4);
      memset(m->idx, 0, (size_t)m->slots * 4);
      for (int64_t i = 0; i < n; i++) tr_map_place(m, i);
    }
  }
  tr_ent *e = &m->e[m->used];
  e->key = k;
  e->val = v;
  e->w = (h << 3) | (uint64_t)state;
  if (state & 1) tr_map_last = m->used;
  tr_map_place(m, m->used++);
}

static int64_t tr_map_set_over(int64_t mw, int64_t k, int64_t v);

API int64_t tr_map_set(int64_t mw, int64_t k, int64_t v) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  int refs = TR_H(mw)->refs;
  if (refs & TR_VALUES) tr_retain(v);
  int64_t at = tr_map_last;
  uint64_t h = 0;
  if (!((uint64_t)at < (uint64_t)m->used && (TR_EL(m->e[at]) & 1) && m->e[at].key == k)) {
    h = tr_hash(m, k);
    at = tr_map_find(m, k, h);
  }
  if (at >= 0 && (TR_EL(m->e[at]) & 1)) {
    int64_t old = m->e[at].val;
    m->e[at].val = v;
    if (refs & TR_VALUES) tr_drop(old);
    return 0;
  }
  if (m->base) return tr_map_set_over(mw, k, v);
  tr_map_add(m, refs, k, v, h, TR_E_NEW);
  m->len++;
  return 0;
}

/* What a map over another stands for, in order, as entries in a block for
 * the caller to free (nothing in them is counted). */
static tr_ent *tr_map_all(const tr_map *m, int64_t *count) {
  const tr_map *b = m->base;
  tr_ent *out = malloc((size_t)(m->len + 1) * sizeof(tr_ent));
  if (!out) tr_die("out of memory");
  int64_t n = 0;
  for (int64_t i = 0; i < b->used; i++) {
    const tr_ent *e = &b->e[i];
    if (!TR_EL(*e)) continue;
    int64_t at = m->used ? tr_map_find(m, e->key, TR_EH(*e)) : -1;
    if (at < 0) out[n++] = *e;
    else if (TR_EL(m->e[at]) == TR_E_OVER) {
      out[n] = *e;
      out[n++].val = m->e[at].val;
    }
  }
  for (int64_t i = 0; i < m->used; i++)
    if (TR_EL(m->e[i]) == TR_E_NEW || TR_EL(m->e[i]) == TR_E_BACK) out[n++] = m->e[i];
  *count = n;
  return out;
}

/* Gives map `m` what map `c` holds, in place of what it held; `c`, which
 * nothing else holds, is freed. */
static void tr_map_take(int64_t mw, int64_t cw) {
  tr_map *m = (tr_map *)mw, *c = (tr_map *)cw;
  int refs = TR_H(mw)->refs;
  if (refs)
    for (int64_t i = 0; i < m->used; i++)
      if (TR_EL(m->e[i])) {
        if (refs & TR_KEYS) tr_drop(m->e[i].key);
        if ((refs & TR_VALUES) && (TR_EL(m->e[i]) & 1)) tr_drop(m->e[i].val);
      }
  if (m->e != (tr_ent *)(m + 1)) tr_free_block(m->e);
  if (m->idx) tr_free_block(m->idx);
  tr_map *b = m->base;
  m->len = c->len;
  m->used = c->used;
  if (c->e == (tr_ent *)(c + 1)) {
    m->e = (tr_ent *)(m + 1);
    memcpy(m->e, c->e, (size_t)c->used * sizeof(tr_ent));
    m->cap = TR_MAP_ROOM;
  } else {
    m->e = c->e;
    m->cap = c->cap;
  }
  m->slots = c->slots;
  m->idx = c->idx;
  m->base = 0;
  c->len = c->used = 0;
  c->e = (tr_ent *)(c + 1);
  c->cap = TR_MAP_ROOM;
  c->slots = 0;
  c->idx = 0;
  tr_drop(cw);
  if (b && (int64_t)b != cw) tr_drop((int64_t)b);
}

API int64_t tr_map_remove(int64_t mw, int64_t k);

/* Before a map over another gains an entry: makes it plain if nothing else
 * holds its base, or if it has too many entries of its own. */
static NOINLINE void tr_map_settle(int64_t mw) {
  tr_map *m = (tr_map *)mw, *b = m->base;
  int refs = TR_H(mw)->refs;
  if (TR_RC(TR_H(b)) == 1) {
    /* The base is this map's alone: its entries go into it, in order. */
    for (int64_t i = 0; i < m->used; i++) {
      tr_ent *e = &m->e[i];
      if (!TR_EL(*e)) continue;
      if (TR_EL(*e) == TR_E_GONE || TR_EL(*e) == TR_E_BACK) tr_map_remove((int64_t)b, e->key);
      if (TR_EL(*e) & 1) tr_map_set((int64_t)b, e->key, e->val);
    }
    tr_map_take(mw, (int64_t)b);
    return;
  }
  int64_t limit = 16 + 3 * (int64_t)__builtin_sqrt((double)b->len);
  if (m->used < limit) return;
  int64_t n, cw = tr_map_new(m->text);
  TR_H(cw)->refs = refs;
  tr_ent *all = tr_map_all(m, &n);
  for (int64_t i = 0; i < n; i++) tr_map_set(cw, all[i].key, all[i].val);
  free(all);
  tr_copies++;
  tr_copied += (size_t)n * 2;
#ifdef TR_LINES
  if (tr_lines) tr_line_add(tr_line_copied, tr_at, (size_t)n * 2);
#endif
  tr_map_take(mw, cw);
}

static NOINLINE int64_t tr_map_set_over(int64_t mw, int64_t k, int64_t v) {
  tr_map *m = (tr_map *)mw;
  int refs = TR_H(mw)->refs;
  tr_map_settle(mw);
  if (!m->base) {
    tr_map_set(mw, k, v);
    if (refs & TR_VALUES) tr_drop(v); /* (counted once already) */
    return 0;
  }
  uint64_t h = tr_hash(m, k);
  int64_t at = tr_map_find(m, k, h);
  if (at >= 0) {
    /* Removed from the base, and now back: last in the order. */
    TR_ESET(m->e[at], 0);
    if (refs & TR_KEYS) tr_drop(m->e[at].key);
    tr_map_add(m, refs, k, v, h, TR_E_BACK);
    m->len++;
  } else if (tr_map_find(m->base, k, h) >= 0) {
    tr_map_add(m, refs, k, v, h, TR_E_OVER);
  } else {
    tr_map_add(m, refs, k, v, h, TR_E_NEW);
    m->len++;
  }
  return 0;
}

API int64_t tr_map_has(int64_t mw, int64_t k) {
  return tr_map_val((tr_map *)mw, k) != 0;
}

API int64_t tr_map_get_or(int64_t mw, int64_t k, int64_t d) {
  TR_USE(mw);
  int64_t *at = tr_map_val((tr_map *)mw, k);
  int64_t v = at ? *at : d;
  return TR_H(mw)->refs & TR_VALUES ? tr_retain(v) : v;
}

static NOINLINE void tr_map_none(int64_t mw, int64_t k) {
  char buf[160];
  if (((tr_map *)mw)->text == 2) {
    snprintf(buf, sizeof buf, "map has no such key (to see it, print the key with `str(k)` before the lookup, or ask `has(m, k)` first)");
  } else if (((tr_map *)mw)->text) {
    tr_text *t = (tr_text *)k;
    snprintf(buf, sizeof buf, "map has no key \"%.*s\"", (int)(t->len > 100 ? 100 : t->len), t->d);
  } else {
    snprintf(buf, sizeof buf, "map has no key %lld", (long long)k);
  }
  tr_die(buf);
}

API int64_t tr_map_get(int64_t mw, int64_t k) {
  int64_t *at = tr_map_val((tr_map *)mw, k);
  if (!at) tr_map_none(mw, k);
  return TR_H(mw)->refs & TR_VALUES ? tr_retain(*at) : *at;
}

/* A map's value to read and no more (see tr_list_at). */
API int64_t tr_map_at(int64_t mw, int64_t k) {
  int64_t *at = tr_map_val((tr_map *)mw, k);
  if (!at) tr_map_none(mw, k);
  return *at;
}

API int64_t tr_map_remove(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  int refs = TR_H(mw)->refs;
  if (m->base) tr_map_settle(mw);
  uint64_t h = tr_hash(m, k);
  int64_t at = tr_map_find(m, k, h);
  if (at >= 0) {
    tr_ent *e = &m->e[at];
    if (TR_EL(*e) == TR_E_GONE) return 0;
    if ((refs & TR_VALUES)) tr_drop(e->val);
    m->len--;
    if (TR_EL(*e) == TR_E_NEW) {
      TR_ESET(*e, 0);
      if (refs & TR_KEYS) tr_drop(e->key);
    } else {
      /* (The base has the key: what is left says it is gone.) */
      TR_ESET(*e, TR_E_GONE);
      e->val = 0;
    }
  } else if (m->base && tr_map_find(m->base, k, h) >= 0) {
    tr_map_add(m, refs, k, 0, h, TR_E_GONE);
    m->len--;
  }
  return 0;
}

API int64_t tr_map_len(int64_t mw) { return ((tr_map *)mw)->len; }

/* Keys in the order they were first added. */
API int64_t tr_map_keys(int64_t mw) {
  tr_map *m = (tr_map *)mw;
  int64_t out = tr_list_new(m->len);
  if (TR_H(mw)->refs & TR_KEYS) TR_H(out)->refs = TR_ITEMS;
  if (m->base) {
    int64_t n;
    tr_ent *all = tr_map_all(m, &n);
    for (int64_t i = 0; i < n; i++) tr_push(out, all[i].key);
    free(all);
    return out;
  }
  for (int64_t i = 0; i < m->used; i++)
    if (TR_EL(m->e[i])) tr_push(out, m->e[i].key);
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
    if (h->words) {
      int64_t c = tr_list_new((l->len < 1 ? 1 : l->len) * h->words);
      tr_list *o = (tr_list *)c;
      TR_H(c)->words = h->words;
      o->cap /= h->words;
      memcpy(o->d, l->d, (size_t)(l->len * h->words) * 8);
      o->len = l->len;
      if (TR_WM(w)) {
        TR_H(c)->mask |= TR_WM(w) << 48;
        for (int64_t i = 0; i < l->len; i++) tr_wide_keep(o->d + i * h->words, TR_WM(w));
      }
      return c;
    }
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
    tr_map *o = (tr_map *)c;
    TR_H(c)->refs = h->refs;
    if (m->base) {
      /* A map over another: the same base, and a copy of its own entries. */
      o->base = (tr_map *)tr_retain((int64_t)m->base);
      for (int64_t i = 0; i < m->used; i++) {
        const tr_ent *e = &m->e[i];
        if (!TR_EL(*e)) continue;
        if ((h->refs & TR_VALUES) && (TR_EL(*e) & 1)) tr_retain(e->val);
        tr_map_add(o, h->refs, e->key, e->val, TR_EH(*e), TR_EL(*e));
      }
      o->len = m->len;
      return c;
    }
    if (m->len >= TR_MAP_SHARE && !tr_map_whole) {
      /* A long map: the copy is a map over it, with nothing of its own yet. */
      o->base = (tr_map *)tr_retain(w);
      o->len = m->len;
      return c;
    }
    for (int64_t i = 0; i < m->used; i++)
      if (TR_EL(m->e[i])) tr_map_set(c, m->e[i].key, m->e[i].val);
    return c;
  }
  return tr_retain(w); /* text and big integers are never changed */
}

/* The block in the word at this address, as one nothing else refers to. */
HOT int64_t tr_own(int64_t at) {
  int64_t *slot = (int64_t *)at, w = *slot;
  /* (A value held in the word itself is given a block to be changed in.) */
  if (TR_SMALL(w)) {
    int64_t *p = (int64_t *)tr_alloc(2, 0);
    p[0] = TR_SMALL_TAG(w);
    p[1] = TR_SMALL_VAL(w);
    *slot = (int64_t)p;
    return (int64_t)p;
  }
  uint32_t rc = TR_RC(TR_H(w));
  if (rc == 1) return w;
#ifdef TR_THREADS
  /* (Once the threads it was shared with are done, the last reference to a
   * shared block has it to itself again.) */
  if (rc == (TR_SHARED | 1)) {
    /* (The one reference is the one being used here: no other thread has
     * a way to it.) */
    TR_H(w)->rc = 1;
    return w;
  }
#endif
  int64_t c = tr_clone(w);
  size_t items = TR_H(w)->kind == TR_LIST ? (size_t)((tr_list *)w)->len : TR_H(w)->kind == TR_REC ? TR_H(w)->words : TR_H(w)->kind == TR_MAP ? (((tr_map *)c)->base && !((tr_map *)w)->base ? 0 : (size_t)((tr_map *)w)->used * 2) : 2;
  tr_copies++;
  tr_copied += items;
#ifdef TR_LINES
  if (tr_lines) tr_line_add(tr_line_copied, tr_at, items);
#endif
  tr_drop(w);
  *slot = c;
  return c;
}

/* The address of a list's item, and of a map's value for a key it has. */
HOT int64_t tr_list_slot(int64_t lw, int64_t i) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return (int64_t)&l->d[i];
}

/* Adds to the number under a key, which starts at 0: one search. */
API int64_t tr_add_to(int64_t mw, int64_t k, int64_t n) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  if (m->base) {
    int64_t *at = tr_map_val(m, k);
    return tr_map_set(mw, k, (int64_t)((uint64_t)(at ? *at : 0) + (uint64_t)n));
  }
  int64_t at = tr_map_find(m, k, tr_hash(m, k));
  if (at >= 0) m->e[at].val = (int64_t)((uint64_t)m->e[at].val + (uint64_t)n);
  else tr_map_set(mw, k, n);
  return 0;
}

API int64_t tr_map_slot(int64_t mw, int64_t k) {
  tr_map *m = (tr_map *)mw;
  TR_USE(mw);
  if (m->base) {
    /* What is changed where it is must be this map's own entry. */
    tr_map_settle(mw);
    uint64_t h = tr_hash(m, k);
    int64_t at = tr_map_find(m, k, h);
    if (at >= 0 && (TR_EL(m->e[at]) & 1)) return (int64_t)&m->e[at].val;
    if (at < 0 && m->base) {
      int64_t p = tr_map_find(m->base, k, h);
      if (p >= 0) {
        int64_t v = m->base->e[p].val;
        if (TR_H(mw)->refs & TR_VALUES) tr_retain(v);
        tr_map_add(m, TR_H(mw)->refs, k, v, h, TR_E_OVER);
        return (int64_t)&m->e[m->used - 1].val;
      }
    }
    if (m->base || at < 0) tr_map_none(mw, k);
  }
  int64_t *at = tr_map_val(m, k);
  if (!at) tr_map_none(mw, k);
  return (int64_t)at;
}

/* A map as a plain one, for code that walks its entries: counted, to drop. */
API int64_t tr_map_plain(int64_t mw) {
  tr_map *m = (tr_map *)mw;
  if (!m->base) return tr_retain(mw);
  int64_t n, cw = tr_map_new(m->text);
  TR_H(cw)->refs = TR_H(mw)->refs;
  tr_ent *all = tr_map_all(m, &n);
  for (int64_t i = 0; i < n; i++) tr_map_set(cw, all[i].key, all[i].val);
  free(all);
  return cw;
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

/* Stable merge sort with a Caudle function deciding order: before(a, b) is
 * non-zero when a must come before b. */
typedef int64_t (*tr_before_fn)(int64_t, int64_t);

static void tr_msort_by(int64_t *v, int64_t *tmp, int64_t n, tr_before_fn before) {
  if (n <= 12) {
    for (int64_t i = 1; i < n; i++) {
      int64_t x = v[i], j = i;
      while (j > 0 && before(x, v[j - 1])) {
        v[j] = v[j - 1];
        j--;
      }
      v[j] = x;
    }
    return;
  }
  int64_t h = n / 2;
  tr_msort_by(v, tmp, h, before);
  tr_msort_by(v + h, tmp, n - h, before);
  /* (Two halves already in order are left as they are.) */
  if (!before(v[h], v[h - 1])) return;
  memcpy(tmp, v, (size_t)h * 8);
  int64_t a = 0, b = h, k = 0;
  while (a < h && b < n) v[k++] = before(v[b], tmp[a]) ? v[b++] : tmp[a++];
  while (a < h) v[k++] = tmp[a++];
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
  tr_task_input();
  size_t cap = 1 << 16, len = 0;
  char *buf = tr_mem_bytes(cap);
#ifdef __wasm__
  int c;
  while ((c = TR_GETC()) != EOF) {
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
#include <math.h>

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
/* (nan if either is nan, whichever side it is on.) */
API int64_t tr_float_min(int64_t a, int64_t b) { return tr_f(a) != tr_f(a) ? a : tr_f(b) != tr_f(b) ? b : tr_f(a) < tr_f(b) ? a : b; }
API int64_t tr_float_max(int64_t a, int64_t b) { return tr_f(a) != tr_f(a) ? a : tr_f(b) != tr_f(b) ? b : tr_f(a) > tr_f(b) ? a : b; }
API int64_t tr_int_to_float(int64_t n) { return tr_w((double)n); }
API int64_t tr_sqrt(int64_t a) { return tr_w(sqrt(tr_f(a))); }
/* (A float is kept as its 64 bits: these only change what the word is taken for.) */
API int64_t tr_float_bits(int64_t a) { return a; }
API int64_t tr_bits_float(int64_t a) { return a; }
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
    m = m < tr_f(l->d[i]) ? m : tr_f(l->d[i]); /* as min(a, b) does, item by item */
  return tr_w(m);
}
API int64_t tr_max_floats(int64_t lw) {
  tr_list *l = (tr_list *)lw;
  tr_need_items(l, "max of an empty list");
  double m = tr_f(l->d[0]);
  for (int64_t i = 1; i < l->len; i++)
    m = m > tr_f(l->d[i]) ? m : tr_f(l->d[i]);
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

TR_OWN int tr_argc;
TR_OWN char **tr_argv;
API void tr_set_args(int argc, char **argv) {
  tr_argc = argc;
  tr_argv = argv;
  /* (So that a program that makes no block still reports that it made none.) */
  if (!tr_mem_ready) tr_mem_init();
#ifdef TR_PROFILE
  atexit(tr_profile_out);
  tr_lines_start();
#endif
}

/* The program's arguments, without its own name. */
API int64_t tr_args(void) {
  int64_t out = tr_ref_list(4);
  for (int i = 1; i < tr_argc; i++) tr_push_own(out, tr_text_new((int64_t)tr_argv[i], (int64_t)strlen(tr_argv[i])));
#ifndef __wasm__
  /* Under `caudle run -- a b`, the tool leaves them here, each ended by
   * the byte 31. */
  const char *given = tr_argv ? NULL : getenv("CAUDLE_RUN_ARGS");
  while (given && *given) {
    const char *end = strchr(given, 31);
    if (!end) break;
    tr_push_own(out, tr_text_new((int64_t)given, (int64_t)(end - given)));
    given = end + 1;
  }
#endif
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
API int64_t tr_printed(void) { return tr_nowhere(); }
API int64_t tr_exit(int64_t c) { (void)c; return tr_nowhere(); }
#else
#include <dirent.h>
#include <errno.h>
#include <sys/stat.h>
#include <time.h>

/* A text as a C string, in memory the caller frees with tr_free_block. */
static char *tr_cstr(int64_t tw) {
  tr_text *t = (tr_text *)tw;
  /* The system reads a name up to its first zero byte: one with a zero
   * byte in it would quietly name some other file. */
  if (memchr(t->d, 0, (size_t)t->len)) tr_die("a file or variable name cannot hold a zero byte");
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
  /* An ordinary file says how long it is: read straight into the text. */
  struct stat st;
  if (fstat(fileno(f), &st) == 0 && S_ISREG(st.st_mode) && st.st_size > 0) {
    size_t want = (size_t)st.st_size;
    tr_text *t = tr_mem_bytes(sizeof(tr_text) + want);
    size_t had = fread(t->d, 1, want, f);
    int more = had == want && fgetc(f) != EOF;
    if (!ferror(f) && !more) {
      fclose(f);
      t->len = (int64_t)had;
      return tr_ok((int64_t)t, 1);
    }
    /* (It changed while being read, or could not be: start again the slow way.) */
    tr_free_block(t);
    if (ferror(f)) {
      fclose(f);
      return tr_bad("cannot read", pw);
    }
    rewind(f);
  }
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

/* In a test, whose standard output is a file made for it: what has been
 * printed since the test began, or since this was last asked. */
TR_OWN off_t tr_printed_at;
API int64_t tr_printed(void) {
#define at tr_printed_at
  struct stat st;
  fflush(stdout);
  if (fstat(1, &st) != 0 || !S_ISREG(st.st_mode) || st.st_size < at) tr_die("printed() is only for tests");
  size_t n = (size_t)(st.st_size - at);
  char *buf = tr_mem_bytes(n + 1);
  ssize_t got = pread(1, buf, n, at);
  if (got < 0) tr_die("printed() is only for tests");
  at += got;
  int64_t t = tr_text_new((int64_t)buf, (int64_t)got);
  tr_free_block(buf);
  return t;
#undef at
}

API int64_t tr_eprint(int64_t tw) {
  tr_text *t = (tr_text *)tw;
#ifdef TR_THREADS
  if (TR_T->job) {
    tr_job_out(1, t->d, (size_t)t->len);
    tr_job_out(1, "\n", 1);
    return 0;
  }
#endif
  fflush(stdout);
  fwrite(t->d, 1, (size_t)t->len, stderr);
  fputc('\n', stderr);
  return 0;
}

API int64_t tr_exit(int64_t code) {
  tr_job_stop(0, (int)code);
  /* (Like a fault, `exit` frees nothing on its way out.) */
  if (getenv("CAUDLE_RC_STATS")) fprintf(stderr, "[rc] not counted: the program ended by `exit`, which frees nothing on its way out\n");
  tr_dying_of_fault = 1;
  fflush(stdout);
#ifndef TR_STATIC
  if (tr_ending) tr_ending();
#endif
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
  /* The fewest digits that read back as the same number. (If p digits do,
   * so do p + 1: found by halving, in at most five tries.) */
  if (d == (double)(int64_t)d && fabs(d) < 1e15) {
    snprintf(buf, sizeof buf, "%.*f", 1, d);
    return tr_text_new((int64_t)buf, (int64_t)strlen(buf));
  }
  int lo = 1, hi = 17;
  while (lo < hi) {
    int mid = (lo + hi) / 2;
    snprintf(buf, sizeof buf, "%.*e", mid - 1, d);
    if (strtod(buf, 0) == d) hi = mid; else lo = mid + 1;
  }
  int p = lo;
  snprintf(buf, sizeof buf, "%.*e", p - 1, d);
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
 * A function value is the id. This is how Caudle calls one held in a variable
 * and how Rust calls back into Caudle. In development the id goes through the
 * slot table (or back into the interpreter); a release build has a table of
 * all its functions. */
/* ---- more for text, lists and maps ---- */

static int tr_same(int64_t a, int64_t b);

API int64_t tr_starts_with(int64_t tw, int64_t pw) {
  tr_text *t = (tr_text *)tw, *p = (tr_text *)pw;
  return p->len <= t->len && memcmp(t->d, p->d, (size_t)p->len) == 0;
}

/* Whether `p` is what `t` holds from byte `at` on. (No text is made.) */
API int64_t tr_starts_at(int64_t tw, int64_t pw, int64_t at) {
  tr_text *t = (tr_text *)tw, *p = (tr_text *)pw;
  return at >= 0 && at <= t->len && p->len <= t->len - at && memcmp(t->d + at, p->d, (size_t)p->len) == 0;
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
  int64_t n = 0, i, at = 0;
  for (i = 0; (i = tr_seek(t, f, i)) >= 0; i += f->len) n++;
  if (n == 0) return tr_retain(tw);
  tr_text *r = tr_mem_bytes(sizeof(tr_text) + (size_t)(t->len + n * (o->len - f->len)));
  r->len = t->len + n * (o->len - f->len);
  char *p = r->d;
  while ((i = tr_seek(t, f, at)) >= 0) {
    memcpy(p, t->d + at, (size_t)(i - at));
    p += i - at;
    memcpy(p, o->d, (size_t)o->len);
    p += o->len;
    at = i + f->len;
  }
  memcpy(p, t->d + at, (size_t)(t->len - at));
  return (int64_t)r;
}

/* The position of the first item equal to x, or -1. */
API int64_t tr_list_index_of(int64_t lw, int64_t x) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if (TR_H(lw)->refs) {
    /* (A list of texts: compared here, without the general comparison.) */
    if (x && !TR_SMALL(x) && TR_H(x)->kind == TR_RAW && !TR_H(x)->refs) {
      const tr_text *t = (const tr_text *)x;
      for (int64_t i = 0; i < l->len; i++) {
        const tr_text *u = (const tr_text *)l->d[i];
        if (u == t || (u->len == t->len && memcmp(u->d, t->d, (size_t)t->len) == 0)) return i;
      }
      return -1;
    }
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
  if (m->base) {
    int64_t n;
    tr_ent *all = tr_map_all(m, &n);
    for (int64_t i = 0; i < n; i++) tr_push(out, all[i].val);
    free(all);
    return out;
  }
  for (int64_t i = 0; i < m->used; i++)
    if (TR_EL(m->e[i])) tr_push(out, m->e[i].val);
  return out;
}

static int64_t tr_sort(int64_t lw, int text);

/* The items without later repeats, in order: a map's keys are that. */
static int64_t tr_unique(int64_t lw, int text) {
  tr_list *l = (tr_list *)lw;
  int64_t m = tr_map_new(text);
  for (int64_t i = 0; i < l->len; i++) tr_map_set(m, l->d[i], 0);
  int64_t out = tr_map_keys(m);
  tr_drop(m);
  return out;
}
API int64_t tr_unique_ints(int64_t lw) { return tr_unique(lw, 0); }
API int64_t tr_unique_texts(int64_t lw) { return tr_unique(lw, 1); }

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
API int64_t tr_sorted_floats(int64_t lw) {
  int64_t out = tr_slice(lw, 0, ((tr_list *)lw)->len);
  tr_sort(out, 2);
  return out;
}

/* ---- equality ----
 *
 * Two values of one type are equal when they hold the same things: the same
 * fields, items in the same order, the same keys with equal values. The
 * checker has refused types that hold a float, a function or a Rust value,
 * so every word here is either a number to compare or a block to look into. */
static int tr_big_cmp(int64_t aw, int64_t bw);

/* A list of structs whose fields are all numbers holds, in a program that
 * is all compiled code, the fields themselves: `k` words for each item,
 * one after another, and no block for any of them. The list's header says
 * so (`words` is k); its `len` and `cap` count items. A struct taken out
 * of such a list as a value is a block made then; one put in is copied
 * in. Compiled code that knows the type calls these, with k. */
API int64_t tr_wide_new(int64_t cap, int64_t k) {
  int64_t lw = tr_list_new((cap < 1 ? 1 : cap) * k);
  tr_list *l = (tr_list *)lw;
  TR_H(lw)->words = (uint16_t)k;
  l->cap /= k;
  return lw;
}

/* Such a list whose items hold references: `m` has a bit for each field
 * that is one. The list then owns a reference for each such field of each
 * item, as a block of the struct would. */
API int64_t tr_wide_masked(int64_t lw, int64_t m) {
  TR_H(lw)->mask = (TR_H(lw)->mask & TR_SIZE_BITS) | ((uint64_t)m << 48);
  return lw;
}

HOT int64_t *tr_wide_at(int64_t lw, int64_t i, int64_t k) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  return l->d + i * k;
}

static int64_t tr_wide_block(const int64_t *from, int64_t k) {
  int64_t b = tr_alloc_raw(k, 0);
  memcpy((void *)b, from, (size_t)k * 8);
  return b;
}

/* A block of an item's fields, which takes over the references they hold. */
static int64_t tr_wide_blockm(const int64_t *from, int64_t k, uint64_t m) {
  int64_t b = tr_alloc_raw(k, (int64_t)m);
  memcpy((void *)b, from, (size_t)k * 8);
  return b;
}

HOT int64_t tr_wide_get(int64_t lw, int64_t i, int64_t k) {
  const int64_t *at = tr_wide_at(lw, i, k);
  tr_wide_keep(at, TR_WM(lw));
  return tr_wide_blockm(at, k, TR_WM(lw));
}

HOT int64_t tr_wide_set(int64_t lw, int64_t i, int64_t v, int64_t k) {
  int64_t *at = tr_wide_at(lw, i, k);
  uint64_t m = TR_WM(lw);
  if (m) {
    int64_t old[16];
    memcpy(old, at, (size_t)k * 8);
    tr_wide_keep((int64_t *)v, m);
    memcpy(at, (void *)v, (size_t)k * 8);
    tr_wide_free(old, m);
    return 0;
  }
  memcpy(at, (void *)v, (size_t)k * 8);
  return 0;
}

static void tr_wide_fit(tr_list *l, int64_t n, int64_t k) {
  if (n <= l->cap) return;
  int64_t cap = l->cap * 2 > n ? l->cap * 2 : n;
  if (l->d == tr_list_own(l)) {
    int64_t *d = tr_mem_bytes((size_t)(cap * k) * 8);
    memcpy(d, l->d, (size_t)(l->len * k) * 8);
    l->d = d;
  } else {
    l->d = tr_grow(l->d, (size_t)(cap * k) * 8);
  }
  l->cap = cap;
}

API int64_t tr_wide_reserve(int64_t lw, int64_t n, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if (n < 0 || n > (INT64_C(1) << 40)) tr_die("reserve: the room asked for is negative or too large");
  int64_t want = l->len + n;
  if (want <= l->cap) return 0;
  if (l->d == tr_list_own(l)) {
    int64_t *d = tr_mem_bytes((size_t)(want * k) * 8);
    memcpy(d, l->d, (size_t)(l->len * k) * 8);
    l->d = d;
  } else {
    l->d = tr_grow(l->d, (size_t)(want * k) * 8);
  }
  l->cap = want;
  return 0;
}

/* Room for one more item at the end: where its fields go. */
HOT int64_t *tr_wide_room(int64_t lw, int64_t k) {
  tr_list *l = (tr_list *)lw;
  TR_USE(lw);
  if (l->len == l->cap) tr_wide_fit(l, l->len + 1, k);
  return l->d + l->len++ * k;
}

HOT int64_t tr_wide_push(int64_t lw, int64_t v, int64_t k) {
  int64_t *to = tr_wide_room(lw, k);
  memcpy(to, (void *)v, (size_t)k * 8);
  tr_wide_keep(to, TR_WM(lw));
  return 0;
}

/* Takes the last item off: where its fields still are, until the next push.
 * (The references they hold are now the caller's.) */
HOT int64_t *tr_wide_last(int64_t lw, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if (l->len == 0) tr_die("pop from an empty list");
  l->len--;
  return l->d + l->len * k;
}

API int64_t tr_wide_pop(int64_t lw, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if (l->len == 0) tr_die("pop from an empty list");
  l->len--;
  return tr_wide_blockm(l->d + l->len * k, k, TR_WM(lw));
}

API int64_t tr_wide_insert(int64_t lw, int64_t i, int64_t v, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i > (uint64_t)l->len) tr_range(i, l->len);
  tr_wide_room(lw, k);
  memmove(l->d + (i + 1) * k, l->d + i * k, (size_t)((l->len - 1 - i) * k) * 8);
  memcpy(l->d + i * k, (void *)v, (size_t)k * 8);
  tr_wide_keep(l->d + i * k, TR_WM(lw));
  return 0;
}

API int64_t tr_wide_remove_at(int64_t lw, int64_t i, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if ((uint64_t)i >= (uint64_t)l->len) tr_range(i, l->len);
  int64_t v = tr_wide_blockm(l->d + i * k, k, TR_WM(lw));
  memmove(l->d + i * k, l->d + (i + 1) * k, (size_t)((l->len - 1 - i) * k) * 8);
  l->len--;
  return v;
}

/* (`v` is a block of the struct, whose mask says which fields are references.) */
API int64_t tr_wide_repeat(int64_t v, int64_t n, int64_t k) {
  if (n < 0) tr_die("repeat: the count is negative");
  uint64_t m = TR_H(v)->mask;
  int64_t out = tr_wide_masked(tr_wide_new(n, k), (int64_t)m);
  tr_list *l = (tr_list *)out;
  for (int64_t i = 0; i < n; i++) {
    memcpy(l->d + i * k, (void *)v, (size_t)k * 8);
    tr_wide_keep((int64_t *)v, m);
  }
  l->len = n;
  return out;
}

API int64_t tr_wide_reverse(int64_t lw, int64_t k) {
  tr_list *l = (tr_list *)lw;
  for (int64_t a = 0, b = l->len - 1; a < b; a++, b--)
    for (int64_t f = 0; f < k; f++) {
      int64_t t = l->d[a * k + f];
      l->d[a * k + f] = l->d[b * k + f];
      l->d[b * k + f] = t;
    }
  return 0;
}

API int64_t tr_wide_slice(int64_t lw, int64_t from, int64_t to, int64_t k) {
  tr_list *l = (tr_list *)lw;
  if (from < 0 || to < from || to > l->len) {
    char buf[112];
    snprintf(buf, sizeof buf, "slice range %lld..%lld is out of range (length %lld)", (long long)from,
             (long long)to, (long long)l->len);
    tr_die(buf);
  }
  uint64_t m = TR_WM(lw);
  int64_t out = tr_wide_masked(tr_wide_new(to - from, k), (int64_t)m);
  tr_list *o = (tr_list *)out;
  memcpy(o->d, l->d + from * k, (size_t)((to - from) * k) * 8);
  o->len = to - from;
  if (m)
    for (int64_t i = 0; i < o->len; i++) tr_wide_keep(o->d + i * k, m);
  return out;
}

API int64_t tr_wide_concat(int64_t aw, int64_t bw, int64_t k) {
  tr_list *a = (tr_list *)aw, *b = (tr_list *)bw;
  uint64_t m = TR_WM(aw) | TR_WM(bw);
  int64_t out = tr_wide_masked(tr_wide_new(a->len + b->len, k), (int64_t)m);
  tr_list *o = (tr_list *)out;
  memcpy(o->d, a->d, (size_t)(a->len * k) * 8);
  memcpy(o->d + a->len * k, b->d, (size_t)(b->len * k) * 8);
  o->len = a->len + b->len;
  if (m)
    for (int64_t i = 0; i < o->len; i++) tr_wide_keep(o->d + i * k, m);
  return out;
}

static int tr_same(int64_t a, int64_t b);

/* Whether two items' fields are equal: a number is, when it is the same
 * word; a reference, when what it refers to is equal. */
static int tr_wide_same(const int64_t *x, const int64_t *y, int64_t k, uint64_t m) {
  if (!m) return memcmp(x, y, (size_t)k * 8) == 0;
  for (int64_t f = 0; f < k; f++)
    if ((m >> f) & 1 ? !tr_same(x[f], y[f]) : x[f] != y[f]) return 0;
  return 1;
}

API int64_t tr_wide_eq(int64_t x, int64_t y, int64_t k, int64_t m) {
  return tr_wide_same((const int64_t *)x, (const int64_t *)y, k, (uint64_t)m);
}

API int64_t tr_wide_index_of(int64_t lw, int64_t x, int64_t k) {
  tr_list *l = (tr_list *)lw;
  for (int64_t i = 0; i < l->len; i++)
    if (tr_wide_same(l->d + i * k, (const int64_t *)x, k, TR_WM(lw))) return i;
  return -1;
}

API int64_t tr_wide_contains(int64_t lw, int64_t x, int64_t k) { return tr_wide_index_of(lw, x, k) >= 0; }

/* The same items as a list of blocks, for what works on those; and back. */
static int64_t tr_wide_narrow(int64_t lw, int64_t k) {
  tr_list *l = (tr_list *)lw;
  int64_t out = tr_ref_list(l->len);
  for (int64_t i = 0; i < l->len; i++) {
    tr_wide_keep(l->d + i * k, TR_WM(lw));
    tr_push_own(out, tr_wide_blockm(l->d + i * k, k, TR_WM(lw)));
  }
  return out;
}

/* A list of blocks, which this takes over, as a list of their fields. */
API int64_t tr_widen(int64_t w, int64_t k) {
  if (TR_H(w)->words) return w;
  tr_list *l = (tr_list *)w;
  int64_t out = tr_wide_new(l->len, k);
  tr_list *o = (tr_list *)out;
  for (int64_t i = 0; i < l->len; i++) {
    memcpy(o->d + i * k, (void *)l->d[i], (size_t)k * 8);
    tr_wide_keep(o->d + i * k, TR_H(l->d[i])->mask);
    if (TR_H(l->d[i])->mask) tr_wide_masked(out, (int64_t)TR_H(l->d[i])->mask);
  }
  o->len = l->len;
  tr_drop(w);
  return out;
}

API int64_t tr_wide_sort_by(int64_t lw, int64_t before, int64_t k) {
  tr_list *l = (tr_list *)lw;
  int64_t n = tr_wide_narrow(lw, k);
  int64_t len = l->len;
  tr_sort_by(n, before);
  if (l->len != len) tr_die("sort_by: the list changed length while it was being sorted");
  /* (The blocks hold the same references the items do, in another order:
   * the items' own stand for what they hold after as before.) */
  for (int64_t i = 0; i < len; i++) memcpy(l->d + i * k, (void *)((tr_list *)n)->d[i], (size_t)k * 8);
  tr_drop(n);
  return 0;
}

static int tr_same(int64_t a, int64_t b) {
  if (a == b) return 1;
  /* (One of them in its word, the other perhaps in a block.) */
  if (TR_SMALL(a) || TR_SMALL(b)) {
    if (TR_SMALL(a) && TR_SMALL(b)) return 0;
    int64_t s = TR_SMALL(a) ? a : b, *p = (int64_t *)(TR_SMALL(a) ? b : a);
    return TR_H(p)->words == 2 && TR_H(p)->mask == 0 && p[0] == TR_SMALL_TAG(s) && p[1] == TR_SMALL_VAL(s);
  }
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
      if ((ha->mask | hb->mask) == 0) return memcmp(x, y, (size_t)n * 8) == 0;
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
      if (ha->words && TR_WM(a)) {
        for (int64_t i = 0; i < x->len; i++)
          if (!tr_wide_same(x->d + i * ha->words, y->d + i * ha->words, ha->words, TR_WM(a))) return 0;
        return 1;
      }
      if (ha->words) return memcmp(x->d, y->d, (size_t)(x->len * ha->words) * 8) == 0;
      if (!ha->refs) return memcmp(x->d, y->d, (size_t)x->len * 8) == 0;
      for (int64_t i = 0; i < x->len; i++)
        if (!tr_same(x->d[i], y->d[i])) return 0;
      return 1;
    }
    default: {
      tr_map *x = (tr_map *)a, *y = (tr_map *)b;
      if (x->len != y->len) return 0;
      if (x->base || y->base) {
        if (x->base && x->base == y->base && x->used == 0 && y->used == 0) return 1;
        int64_t n, same = 1;
        tr_ent *all = x->base ? tr_map_all(x, &n) : 0;
        if (!all) n = x->used;
        for (int64_t i = 0; i < n && same; i++) {
          const tr_ent *e = all ? &all[i] : &x->e[i];
          if (!TR_EL(*e)) continue;
          const int64_t *at = tr_map_val(y, e->key);
          if (!at) same = 0;
          else if (ha->refs & TR_VALUES ? !tr_same(e->val, *at) : e->val != *at) same = 0;
        }
        free(all);
        return same;
      }
      for (int64_t i = 0; i < x->used; i++) {
        if (!TR_EL(x->e[i])) continue;
        int64_t at = tr_map_find(y, x->e[i].key, TR_EH(x->e[i]));
        if (at < 0) return 0;
        if (ha->refs & TR_VALUES ? !tr_same(x->e[i].val, y->e[at].val) : x->e[i].val != y->e[at].val) return 0;
      }
      return 1;
    }
  }
}

API int64_t tr_eq(int64_t a, int64_t b) { return tr_same(a, b); }

/* ---- any value as text: `str(x)` of a list, map, tuple, struct, enum,
 * option or result, written as a program writes it. The checker gives the
 * value's type as a description:
 *   i b f g t u            int, bool, float, big, text, nothing
 *   L T    M K V    O T    R T    ( T ... )
 *   S full;leaf{name:T ...}       a struct, by its fields
 *   E full;leaf{Name(T ...) ...}  an enum, by its variants
 *   @full;                        a struct or enum described earlier */
typedef struct { char *d; size_t n, cap; const char *name[64]; const char *at[64]; int names; } tr_show;

static void tr_show_put(tr_show *o, const char *p, size_t n) {
  if (o->n + n > o->cap) {
    o->cap = (o->n + n) * 2 + 64;
    o->d = realloc(o->d, o->cap);
    if (!o->d) tr_die("out of memory");
  }
  memcpy(o->d + o->n, p, n);
  o->n += n;
}
#define TR_PUTS(o, lit) tr_show_put(o, lit, sizeof(lit) - 1)

static const char *tr_show_name_end(const char *p) {
  while (*p != ';') p++;
  return p;
}

/* Steps over one type's description, noting the structs and enums in it. */
static const char *tr_show_skip(tr_show *o, const char *p) {
  switch (*p++) {
    case 'L': case 'O': return tr_show_skip(o, p);
    /* (A result: what it holds, then what its error is.) */
    case 'R': return tr_show_skip(o, tr_show_skip(o, p));
    case 'M': return tr_show_skip(o, tr_show_skip(o, p));
    case '(':
      while (*p != ')') p = tr_show_skip(o, p);
      return p + 1;
    case '@': return tr_show_name_end(p) + 1;
    case 'S': case 'E': {
      int e = p[-1] == 'E';
      int known = 0;
      for (int i = 0; i < o->names && !known; i++) known = o->at[i] == p - 1;
      if (!known && o->names < 64) { o->name[o->names] = p; o->at[o->names++] = p - 1; }
      p = tr_show_name_end(p) + 1;
      while (*p != '{') p++;
      p++;
      while (*p != '}') {
        while (*p != (e ? '(' : ':')) p++;
        p++;
        if (e) {
          while (*p != ')') p = tr_show_skip(o, p);
          p++;
        } else {
          p = tr_show_skip(o, p);
        }
      }
      return p + 1;
    }
    default: return p;
  }
}

/* (Written by hand: the wasm build's own printf has no %x.) */
static void tr_show_byte(tr_show *o, unsigned char c) {
  char buf[4] = { '\\', 'x', "0123456789abcdef"[c >> 4], "0123456789abcdef"[c & 15] };
  tr_show_put(o, buf, 4);
}

static void tr_show_text(tr_show *o, int64_t w) {
  const tr_text *t = (const tr_text *)w;
  const unsigned char *b = (const unsigned char *)t->d;
  TR_PUTS(o, "\"");
  for (int64_t i = 0; i < t->len;) {
    unsigned char c = b[i];
    if (c < 0x80) {
      if (c == '"') TR_PUTS(o, "\\\"");
      else if (c == '\\') TR_PUTS(o, "\\\\");
      else if (c == '\n') TR_PUTS(o, "\\n");
      else if (c == '\t') TR_PUTS(o, "\\t");
      else if (c == '\r') TR_PUTS(o, "\\r");
      else if (c < 0x20 || c == 0x7f) tr_show_byte(o, c);
      else tr_show_put(o, (const char *)&c, 1);
      i++;
      continue;
    }
    /* A whole UTF-8 character goes as it is; a byte that is not part of
     * one is written as the byte. */
    int n = c >= 0xf0 && c <= 0xf4 ? 4 : c >= 0xe0 && c < 0xf0 ? 3 : c >= 0xc2 && c < 0xe0 ? 2 : 0;
    int ok = n && i + n <= t->len;
    for (int k = 1; ok && k < n; k++) ok = (b[i + k] & 0xc0) == 0x80;
    if (ok && n == 3) ok = !(c == 0xe0 && b[i + 1] < 0xa0) && !(c == 0xed && b[i + 1] >= 0xa0);
    if (ok && n == 4) ok = !(c == 0xf0 && b[i + 1] < 0x90) && !(c == 0xf4 && b[i + 1] >= 0x90);
    if (ok) {
      tr_show_put(o, (const char *)b + i, (size_t)n);
      i += n;
    } else {
      tr_show_byte(o, c);
      i++;
    }
  }
  TR_PUTS(o, "\"");
}

/* Writes the value `w` of the type described at p; gives where the
 * description goes on. */
static const char *tr_show_at(tr_show *o, const char *p, int64_t w) {
  char buf[32];
  switch (*p++) {
    case 'i': tr_show_put(o, buf, (size_t)snprintf(buf, sizeof buf, "%lld", (long long)w)); return p;
    case 'b': if (w) TR_PUTS(o, "true"); else TR_PUTS(o, "false"); return p;
    case 'u': TR_PUTS(o, "()"); return p;
    case 'f': case 'g': {
      int64_t t = p[-1] == 'f' ? tr_float_to_text(w) : tr_big_to_text(w);
      tr_show_put(o, ((tr_text *)t)->d, (size_t)((tr_text *)t)->len);
      tr_drop(t);
      return p;
    }
    case 't': TR_USE(w); tr_show_text(o, w); return p;
    case 'L': {
      const tr_list *l = (const tr_list *)w;
      TR_USE(w);
      int64_t k = TR_H(w)->words;
      const char *end = tr_show_skip(o, p);
      TR_PUTS(o, "[");
      for (int64_t i = 0; i < l->len; i++) {
        if (i) TR_PUTS(o, ", ");
        /* (Structs of numbers alone lie in the list itself.) */
        tr_show_at(o, p, k ? (int64_t)(l->d + i * k) : l->d[i]);
      }
      TR_PUTS(o, "]");
      return end;
    }
    case 'M': {
      const char *vp = tr_show_skip(o, p), *end = tr_show_skip(o, vp);
      int64_t plain = tr_map_plain(w);
      const tr_map *m = (const tr_map *)plain;
      int first = 1;
      TR_PUTS(o, "{");
      for (int64_t i = 0; i < m->used; i++) {
        if (!TR_EL(m->e[i])) continue;
        if (!first) TR_PUTS(o, ", ");
        first = 0;
        tr_show_at(o, p, m->e[i].key);
        TR_PUTS(o, ": ");
        tr_show_at(o, vp, m->e[i].val);
      }
      TR_PUTS(o, "}");
      tr_drop(plain);
      return end;
    }
    case 'O':
      if (TR_TAG(w) == 0) {
        TR_PUTS(o, "some(");
        p = tr_show_at(o, p, TR_PART(w, 1));
        TR_PUTS(o, ")");
        return p;
      }
      TR_PUTS(o, "none");
      return tr_show_skip(o, p);
    case 'R':
      if (TR_TAG(w) == 0) {
        TR_PUTS(o, "ok(");
        if (*p == 'u') p++;
        else p = tr_show_at(o, p, TR_PART(w, 1));
        TR_PUTS(o, ")");
        return tr_show_skip(o, p);
      }
      TR_PUTS(o, "err(");
      p = tr_show_at(o, tr_show_skip(o, p), TR_PART(w, 1));
      TR_PUTS(o, ")");
      return p;
    case '(': {
      const int64_t *x = (const int64_t *)w;
      TR_PUTS(o, "(");
      for (int i = 0; *p != ')'; i++) {
        if (i) TR_PUTS(o, ", ");
        p = tr_show_at(o, p, x[i]);
      }
      TR_PUTS(o, ")");
      return p + 1;
    }
    case '@': {
      const char *end = tr_show_name_end(p);
      for (int i = 0; i < o->names; i++) {
        if (memcmp(o->name[i], p, (size_t)(end - p + 1)) == 0) {
          tr_show_at(o, o->at[i], w);
          return end + 1;
        }
      }
      TR_PUTS(o, "?");
      return end + 1;
    }
    case 'S': {
      const int64_t *x = (const int64_t *)w;
      const char *end = tr_show_skip(o, p - 1);
      p = tr_show_name_end(p) + 1;
      const char *leaf = p;
      while (*p != '{') p++;
      tr_show_put(o, leaf, (size_t)(p - leaf));
      p++;
      if (*p == '}') {
        TR_PUTS(o, " {}");
        return end;
      }
      TR_PUTS(o, " { ");
      for (int i = 0; *p != '}'; i++) {
        const char *name = p;
        while (*p != ':') p++;
        if (i) TR_PUTS(o, ", ");
        tr_show_put(o, name, (size_t)(p - name));
        TR_PUTS(o, ": ");
        p = tr_show_at(o, p + 1, x[i]);
      }
      TR_PUTS(o, " }");
      return end;
    }
    case 'E': {
      const char *end = tr_show_skip(o, p - 1);
      int64_t tag = TR_TAG(w);
      p = tr_show_name_end(p) + 1;
      const char *leaf = p;
      while (*p != '{') p++;
      tr_show_put(o, leaf, (size_t)(p - leaf));
      p++;
      TR_PUTS(o, ".");
      for (int64_t v = 0; *p != '}'; v++) {
        const char *name = p;
        while (*p != '(') p++;
        if (v != tag) {
          p++;
          while (*p != ')') p = tr_show_skip(o, p);
          p++;
          continue;
        }
        tr_show_put(o, name, (size_t)(p - name));
        p++;
        if (*p != ')') {
          TR_PUTS(o, "(");
          for (int i = 1; *p != ')'; i++) {
            if (i > 1) TR_PUTS(o, ", ");
            p = tr_show_at(o, p, TR_PART(w, i));
          }
          TR_PUTS(o, ")");
        }
        break;
      }
      return end;
    }
    default: return p;
  }
}

API int64_t tr_any_to_text(int64_t w, int64_t desc) {
  tr_show o;
  o.d = 0;
  o.n = o.cap = 0;
  o.names = 0;
  /* (The description is a text; a copy with an end mark is walked.) */
  const tr_text *t = (const tr_text *)desc;
  char *d = malloc((size_t)t->len + 1);
  if (!d) tr_die("out of memory");
  memcpy(d, t->d, (size_t)t->len);
  d[t->len] = 0;
  tr_show_at(&o, d, w);
  int64_t out = tr_text_new((int64_t)(o.d ? o.d : ""), (int64_t)o.n);
  free(o.d);
  free(d);
  return out;
}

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

/* A call of the code at `f` with n words. */
static int64_t tr_call_ptr(void *f, int64_t *a, int64_t n) {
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
  return r;
}

/* A function value is a block: [kind, target, captured values...].
 *   kind 0: the function with the id `target`.
 *   kind 1: compiled code at `target`, given the captured values after its
 *           arguments.
 *   kind 2: a function written inside one that is being interpreted; the
 *           host knows it by `target`. */
API int64_t tr_call(int64_t fw, int64_t *a, int64_t n) {
  /* (The first word is the kind, and above its low byte how many values
   * were copied in: code that calls reads both at once.) */
  int64_t *b = (int64_t *)fw, kind = b[0] & 255, id = b[1], extra = b[0] >> 8;
  int64_t all[32];
  if (kind != 0) {
    if (n + extra > 16) tr_die("a function value was called with more than 16 values in all");
    for (int64_t i = 0; i < n; i++) all[i] = a[i];
    for (int64_t i = 0; i < extra; i++) all[n + i] = b[2 + i];
    a = all;
    n += extra;
    if (kind == 1) return tr_call_ptr((void *)id, a, n);
  }
#ifdef TR_STATIC
  if (kind != 0) tr_die("internal error: an interpreted function value in a built program");
  return tr_call_ptr(tr_fn_table[id], a, n);
#else
  int64_t at = tr_at, r;
  void *f = kind == 0 ? tr_slots[id] : NULL;
  /* (The host tells the two kinds apart by the sign.) */
  r = f ? tr_call_ptr(f, a, n) : tr_host(kind == 0 ? id : -1 - id, a, n);
  tr_at = at;
  return r;
#endif
}

/* The same, for a caller that passes its arguments' address as a word. */
API int64_t tr_call_value(int64_t fw, int64_t a, int64_t n) { return tr_call(fw, (int64_t *)a, n); }

/* Calling a function value that an expression gave. */
API int64_t tr_apply0(int64_t f) { int64_t a[] = { 0 }; return tr_call(f, a, 0); }
API int64_t tr_apply1(int64_t f, int64_t a0) { int64_t a[] = { a0 }; return tr_call(f, a, 1); }
API int64_t tr_apply2(int64_t f, int64_t a0, int64_t a1) { int64_t a[] = { a0, a1 }; return tr_call(f, a, 2); }
API int64_t tr_apply3(int64_t f, int64_t a0, int64_t a1, int64_t a2) { int64_t a[] = { a0, a1, a2 }; return tr_call(f, a, 3); }
API int64_t tr_apply4(int64_t f, int64_t a0, int64_t a1, int64_t a2, int64_t a3) { int64_t a[] = { a0, a1, a2, a3 }; return tr_call(f, a, 4); }
API int64_t tr_apply5(int64_t f, int64_t a0, int64_t a1, int64_t a2, int64_t a3, int64_t a4) { int64_t a[] = { a0, a1, a2, a3, a4 }; return tr_call(f, a, 5); }
API int64_t tr_apply6(int64_t f, int64_t a0, int64_t a1, int64_t a2, int64_t a3, int64_t a4, int64_t a5) { int64_t a[] = { a0, a1, a2, a3, a4, a5 }; return tr_call(f, a, 6); }

/* A function value made where a function is written inside another. */
API int64_t tr_closure(int64_t kind, int64_t target, int64_t extra, int64_t mask) {
  int64_t *b = (int64_t *)tr_alloc(2 + extra, (int64_t)((uint64_t)mask << 2));
  b[0] = kind | (extra << 8);
  b[1] = target;
  return (int64_t)b;
}


/* Keeps a constant made at its first use: the first one made, if two threads
 * made it at once (the other's stays, unused). */
API int64_t tr_const_set(int64_t *at, int64_t v) {
#ifdef __wasm__
  if (tr_const_count == 1024) return v;
  tr_const_made[tr_const_count++] = at;
#endif
  int64_t none = 0;
  return __atomic_compare_exchange_n(at, &none, v, 0, __ATOMIC_SEQ_CST, __ATOMIC_SEQ_CST) ? v : none;
}

/* ---- parallel jobs ----
 *
 * par_run(k, job) calls job(0) .. job(k - 1), each of which gives a list,
 * and gives the list of those. In a built program the jobs run on worker
 * threads; anywhere else, and inside a job, one after another. Either way
 * the program behaves the same:
 *   - what the jobs print comes out in the jobs' order;
 *   - a fault or `exit` in a job ends the program once the jobs before it
 *     have finished and their output is written, as if they ran in order;
 *   - a job sees every context as it was at the call and cannot change one
 *     it did not set; it cannot read standard input.
 * (What jobs do to files happens in no particular order.) */

/* Marks a block, and all it refers to, as shared between threads. Done by
 * the one thread that has it, before any other is given it. */
static void tr_share(int64_t first) {
  int64_t small[64], *todo = small;
  size_t n = 0, cap = 64;
#define TR_TODO(x) do { \
    int64_t x_ = (x); \
    if (x_ && !TR_SMALL(x_) && (int32_t)TR_RC(TR_H(x_)) >= 0) { \
      TR_H(x_)->rc |= TR_SHARED; \
      if (n == cap) { \
        int64_t *g = malloc(cap * 2 * sizeof *g); \
        if (!g) tr_die("out of memory"); \
        memcpy(g, todo, n * sizeof *g); \
        if (todo != small) free(todo); \
        todo = g; \
        cap *= 2; \
      } \
      todo[n++] = x_; \
    } \
  } while (0)
  TR_TODO(first);
  while (n) {
    int64_t w = todo[--n];
    tr_head *h = TR_H(w);
    if (h->kind == TR_REC) {
      int64_t *p = (int64_t *)w;
      uint64_t m = h->mask;
      for (int i = 0; m; i++, m >>= 1)
        if (m & 1) TR_TODO(p[i]);
    } else if (h->kind == TR_LIST) {
      tr_list *l = (tr_list *)w;
      if (h->refs)
        for (int64_t i = 0; i < l->len; i++) TR_TODO(l->d[i]);
      if (h->words && TR_WM(w))
        for (int64_t i = 0; i < l->len; i++) {
          uint64_t m = TR_WM(w);
          for (int j = 0; m; j++, m >>= 1)
            if (m & 1) TR_TODO(l->d[i * h->words + j]);
        }
    } else if (h->kind == TR_MAP) {
      tr_map *m = (tr_map *)w;
      if (h->refs)
        for (int64_t i = 0; i < m->used; i++)
          if (TR_EL(m->e[i])) {
            if (h->refs & TR_KEYS) TR_TODO(m->e[i].key);
            if ((h->refs & TR_VALUES) && (TR_EL(m->e[i]) & 1)) TR_TODO(m->e[i].val);
          }
      if (m->base) TR_TODO((int64_t)m->base);
    }
  }
#undef TR_TODO
  if (todo != small) free(todo);
}

#ifdef __wasm__
/* A page may hold a value between calls. When a call's memory is emptied,
 * the page names each value it holds, and this tells it (tr_host_keep)
 * every block that value needs: its own, the blocks its lists and maps keep
 * their items in, and all it refers to. tr_host_keep says whether the
 * block is newly named, so that nothing is walked twice. */
extern int tr_host_keep(void *block);
API int64_t tr_keep(int64_t first) {
  int64_t small[64], *todo = small;
  size_t n = 0, cap = 64;
#define TR_TODO(x) do { \
    int64_t x_ = (x); \
    if (x_ && !TR_SMALL(x_) && tr_host_keep(TR_H(x_))) { \
      if (n == cap) { \
        int64_t *g = malloc(cap * 2 * sizeof *g); \
        if (!g) tr_die("out of memory"); \
        memcpy(g, todo, n * sizeof *g); \
        todo = g; \
        cap *= 2; \
      } \
      todo[n++] = x_; \
    } \
  } while (0)
  TR_TODO(first);
  while (n) {
    int64_t w = todo[--n];
    tr_head *h = TR_H(w);
    if (h->kind == TR_REC) {
      int64_t *p = (int64_t *)w;
      uint64_t m = h->mask;
      for (int i = 0; m; i++, m >>= 1)
        if (m & 1) TR_TODO(p[i]);
    } else if (h->kind == TR_LIST) {
      tr_list *l = (tr_list *)w;
      if (l->d != tr_list_own(l)) tr_host_keep(TR_H(l->d - l->off));
      if (h->refs)
        for (int64_t i = 0; i < l->len; i++) TR_TODO(l->d[i]);
      if (h->words && TR_WM(w))
        for (int64_t i = 0; i < l->len; i++) {
          uint64_t m = TR_WM(w);
          for (int j = 0; m; j++, m >>= 1)
            if (m & 1) TR_TODO(l->d[i * h->words + j]);
        }
    } else if (h->kind == TR_MAP) {
      tr_map *m = (tr_map *)w;
      if (m->e != (tr_ent *)(m + 1)) tr_host_keep(TR_H(m->e));
      if (m->idx) tr_host_keep(TR_H(m->idx));
      if (h->refs)
        for (int64_t i = 0; i < m->used; i++)
          if (TR_EL(m->e[i])) {
            if (h->refs & TR_KEYS) TR_TODO(m->e[i].key);
            if ((h->refs & TR_VALUES) && (TR_EL(m->e[i]) & 1)) TR_TODO(m->e[i].val);
          }
      if (m->base) TR_TODO((int64_t)m->base);
    }
  }
#undef TR_TODO
  return 0;
}
#endif

/* Every context that has a value is frozen for the length of a job; `was`
 * keeps what each was, to put back. */
static char *tr_ctx_freeze(void) {
  char *was = malloc(tr_nctxs + 1);
  if (!was) tr_die("out of memory");
  for (size_t i = 0; i < tr_nctxs; i++)
    if (tr_ctxs[i]) {
      was[i] = (char)tr_ctxs[i]->frozen;
      tr_ctxs[i]->frozen = 1;
    }
  return was;
}
static void tr_ctx_thaw(char *was) {
  for (size_t i = 0; i < tr_nctxs; i++)
    if (tr_ctxs[i]) tr_ctxs[i]->frozen = was[i];
  free(was);
}

#ifdef TR_THREADS
typedef struct tr_job {
  int64_t result;
  char *out;          /* records: one byte (0 out, 1 err), eight of length, the bytes */
  size_t len, cap;
  char *fault;        /* the message of a fault that stopped it */
  int stopped, code;  /* ended by a fault (code 2) or by `exit` */
  int done;
  jmp_buf stop;
} tr_job;

static void tr_job_out(int err, const char *p, size_t n) {
  tr_job *j = TR_T->job;
  if (j->len + n + 9 > j->cap) {
    size_t cap = (j->cap + n + 9) * 2 + 256;
    j->out = realloc(j->out, cap);
    if (!j->out) {
      j->cap = j->len = 0;
      tr_die("out of memory");
    }
    j->cap = cap;
  }
  j->out[j->len] = (char)err;
  uint64_t len = n;
  memcpy(j->out + j->len + 1, &len, 8);
  memcpy(j->out + j->len + 9, p, n);
  j->len += n + 9;
}

/* A fault or `exit` on a worker stops its job, not yet the program. */
static void tr_job_stop(const char *msg, int code) {
  tr_job *j = tr_par_active ? tr_me->job : 0;
  if (!j) return;
  j->fault = msg ? strdup(msg) : 0;
  j->code = code;
  j->stopped = 1;
  longjmp(j->stop, 1);
}

typedef struct { int64_t id, v, ref; } tr_ctx_now;
TR_OWN struct {
  pthread_mutex_t lock;
  pthread_cond_t work, news;
  int threads, started;
  uint64_t round;      /* which call of par_run the workers are on */
  int64_t fn, k;
  int64_t next;        /* the next job to take */
  tr_job *jobs;
  tr_ctx_now *ctx;
  size_t nctx;
  int busy;            /* workers still in this round */
  tr_thread **all;
} tr_pool TR_IS({ PTHREAD_MUTEX_INITIALIZER, PTHREAD_COND_INITIALIZER, PTHREAD_COND_INITIALIZER, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 });

static void *tr_worker(void *arg) {
  tr_thread *me = arg;
  tr_me = me;
  /* (Its own stack for the signal that says the stack is full.) */
  stack_t ss;
  ss.ss_sp = malloc(1 << 16);
  ss.ss_size = 1 << 16;
  ss.ss_flags = 0;
  if (ss.ss_sp) sigaltstack(&ss, 0);
  uint64_t seen = 0;
  pthread_mutex_lock(&tr_pool.lock);
  for (;;) {
    while (tr_pool.round == seen) pthread_cond_wait(&tr_pool.work, &tr_pool.lock);
    seen = tr_pool.round;
    pthread_mutex_unlock(&tr_pool.lock);
    for (;;) {
      int64_t c = __atomic_fetch_add(&tr_pool.next, 1, __ATOMIC_RELAXED);
      if (c >= tr_pool.k) break;
      tr_job *j = &tr_pool.jobs[c];
      me->job = j;
      me->in_task = 1;
      if (setjmp(j->stop) == 0) {
        for (size_t i = 0; i < tr_pool.nctx; i++) {
          tr_ctx_now *x = &tr_pool.ctx[i];
          tr_ctx_push(x->id, x->ref ? tr_retain(x->v) : x->v, x->ref);
          me->ctxs[x->id]->frozen = 1;
        }
        j->result = tr_apply1(tr_pool.fn, c);
        for (size_t i = 0; i < tr_pool.nctx; i++) tr_ctx_pop();
      }
      me->job = 0;
      me->in_task = 0;
      int stopped = j->stopped;
      pthread_mutex_lock(&tr_pool.lock);
      j->done = 1;
      pthread_cond_broadcast(&tr_pool.news);
      /* (One that was stopped takes no more: the program is about to end,
       * and what this thread was in the middle of is as it was left.) */
      while (stopped) pthread_cond_wait(&tr_pool.work, &tr_pool.lock);
      pthread_mutex_unlock(&tr_pool.lock);
    }
    pthread_mutex_lock(&tr_pool.lock);
    tr_pool.busy--;
    pthread_cond_broadcast(&tr_pool.news);
  }
  return 0;
}

/* How many workers: CAUDLE_THREADS, or as many as the machine has cores. */
static int tr_thread_count(void) {
  if (tr_pool.threads) return tr_pool.threads;
  const char *asked = getenv("CAUDLE_THREADS");
  long n = asked && *asked ? atol(asked) : sysconf(_SC_NPROCESSORS_ONLN);
  if (n < 1) n = 1;
  if (n > 64) n = 64;
  return tr_pool.threads = (int)n;
}

static void tr_pool_start(void) {
  int n = tr_pool.threads;
  tr_me = &tr_main_thread;
  tr_pool.all = calloc((size_t)n, sizeof *tr_pool.all);
  if (!tr_pool.all) tr_die("out of memory");
  pthread_attr_t at;
  pthread_attr_init(&at);
  pthread_attr_setstacksize(&at, (size_t)256 << 20);
  pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
  for (int i = 0; i < n; i++) {
    pthread_t t;
    tr_pool.all[i] = calloc(1, sizeof(tr_thread));
    if (!tr_pool.all[i] || pthread_create(&t, &at, tr_worker, tr_pool.all[i]) != 0) tr_die("could not start a worker thread");
  }
  pthread_attr_destroy(&at);
  tr_pool.started = 1;
}
#else
static void tr_job_out(int err, const char *p, size_t n) { (void)err; (void)p; (void)n; }
static void tr_job_stop(const char *msg, int code) { (void)msg; (void)code; }
#endif

API int64_t tr_par_run(int64_t k, int64_t fn) {
  if (k < 0) tr_die("par_run: the number of jobs is negative");
  int64_t out = tr_ref_list(k);
#ifdef TR_THREADS
  if (k > 1 && !TR_T->in_task && TR_T == &tr_main_thread && tr_thread_count() > 1) {
    if (!tr_pool.started) tr_pool_start();
    /* What the workers will see: the job and the contexts' values. */
    tr_share(fn);
    tr_ctx_now *ctx = malloc((tr_nctxs + 1) * sizeof *ctx);
    tr_job *jobs = calloc((size_t)k, sizeof *jobs);
    if (!ctx || !jobs) tr_die("out of memory");
    size_t nctx = 0;
    for (size_t i = 0; i < tr_nctxs; i++)
      if (tr_ctxs[i] && tr_ctxs[i]->set) {
        if (tr_ctxs[i]->ref) tr_share(tr_ctxs[i]->v);
        ctx[nctx].id = (int64_t)i;
        ctx[nctx].v = tr_ctxs[i]->v;
        ctx[nctx++].ref = tr_ctxs[i]->ref;
      }
    fflush(stdout);
    pthread_mutex_lock(&tr_pool.lock);
    tr_pool.fn = fn;
    tr_pool.k = k;
    tr_pool.next = 0;
    tr_pool.jobs = jobs;
    tr_pool.ctx = ctx;
    tr_pool.nctx = nctx;
    tr_pool.busy = tr_pool.threads;
    tr_pool.round++;
    if (!tr_tasks_ever) __atomic_store_n(&tr_par_active, 1, __ATOMIC_SEQ_CST);
    pthread_cond_broadcast(&tr_pool.work);
    for (int64_t c = 0; c < k; c++) {
      tr_job *j = &jobs[c];
      while (!j->done) pthread_cond_wait(&tr_pool.news, &tr_pool.lock);
      pthread_mutex_unlock(&tr_pool.lock);
      for (size_t at = 0; at < j->len;) {
        uint64_t n;
        memcpy(&n, j->out + at + 1, 8);
        if (j->out[at]) {
          fflush(stdout);
          fwrite(j->out + at + 9, 1, (size_t)n, stderr);
        } else {
          fwrite(j->out + at + 9, 1, (size_t)n, stdout);
        }
        at += 9 + (size_t)n;
      }
      free(j->out);
      if (j->stopped) {
        /* (The first thread's own fault or exit, now: tr_me is this thread.) */
        if (j->fault) tr_die(j->fault);
        tr_exit(j->code);
      }
      tr_push_own(out, j->result);
      pthread_mutex_lock(&tr_pool.lock);
    }
    while (tr_pool.busy) pthread_cond_wait(&tr_pool.news, &tr_pool.lock);
    if (!tr_tasks_ever) __atomic_store_n(&tr_par_active, 0, __ATOMIC_SEQ_CST);
    pthread_mutex_unlock(&tr_pool.lock);
    /* The workers' counts become the program's. */
    for (int i = 0; i < tr_pool.threads; i++) {
      tr_thread *t = tr_pool.all[i];
      tr_main_thread.made += t->made;
      tr_main_thread.freed += t->freed;
      tr_main_thread.forevers += t->forevers;
      tr_main_thread.copies += t->copies;
      tr_main_thread.copied += t->copied;
      t->made = t->freed = t->forevers = t->copies = t->copied = 0;
    }
    free(jobs);
    free(ctx);
    return out;
  }
#endif
  char *was = tr_ctx_freeze();
  TR_T->in_task++;
  for (int64_t c = 0; c < k; c++) tr_push_own(out, tr_apply1(fn, c));
  TR_T->in_task--;
  tr_ctx_thaw(was);
  return out;
}

/* How many jobs can run at once here. */
API int64_t tr_par_threads(void) {
#ifdef TR_THREADS
  return tr_thread_count();
#else
  return 1;
#endif
}

/* ---- handles: files, sockets ----
 *
 * An open file or connection is a small number. What is read is kept in a
 * buffer per handle, so that lines can be taken from it; writes go
 * straight out. Each call gives a result: an error is a value, not a fault. */
#ifdef __wasm__
static int64_t tr_no_io(void) { tr_die("files, sockets, processes and tasks are not available in a page"); return 0; }
API int64_t tr_is_dir(int64_t p) { (void)p; return tr_no_io(); }
API int64_t tr_file_size(int64_t p) { (void)p; return tr_no_io(); }
API int64_t tr_file_modified(int64_t p) { (void)p; return tr_no_io(); }
API int64_t tr_make_dir(int64_t p) { (void)p; return tr_no_io(); }
API int64_t tr_remove_dir(int64_t p) { (void)p; return tr_no_io(); }
API int64_t tr_rename_file(int64_t a, int64_t b) { (void)a; (void)b; return tr_no_io(); }
API int64_t tr_open_file(int64_t p, int64_t m) { (void)p; (void)m; return tr_no_io(); }
API int64_t tr_h_read(int64_t h, int64_t n) { (void)h; (void)n; return tr_no_io(); }
API int64_t tr_h_read_line(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_h_write(int64_t h, int64_t t) { (void)h; (void)t; return tr_no_io(); }
API int64_t tr_h_close(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_h_seek(int64_t h, int64_t p) { (void)h; (void)p; return tr_no_io(); }
API int64_t tr_h_sync(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_truncate_file(int64_t p, int64_t n) { (void)p; (void)n; return tr_no_io(); }
API int64_t tr_flush(void) { return 0; }
API int64_t tr_h_timeout(int64_t h, int64_t s) { (void)h; (void)s; return tr_no_io(); }
API int64_t tr_tcp_connect(int64_t h, int64_t p) { (void)h; (void)p; return tr_no_io(); }
API int64_t tr_tcp_listen(int64_t h, int64_t p) { (void)h; (void)p; return tr_no_io(); }
API int64_t tr_tcp_accept(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_tcp_port(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_tcp_peer(int64_t h) { (void)h; return tr_no_io(); }
API int64_t tr_sleep(int64_t s) { (void)s; return tr_no_io(); }
API int64_t tr_run_process(int64_t a, int64_t i) { (void)a; (void)i; return tr_no_io(); }
API int64_t tr_run_process_within(int64_t a, int64_t i, int64_t s) { (void)a; (void)i; (void)s; return tr_no_io(); }
#else
#include <fcntl.h>
#include <netdb.h>
#include <poll.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <arpa/inet.h>
#if defined(TR_THREADS)
#define TR_LOCK(m) pthread_mutex_lock(m)
#define TR_UNLOCK(m) pthread_mutex_unlock(m)
TR_OWN pthread_mutex_t tr_handle_lock TR_IS(PTHREAD_MUTEX_INITIALIZER);
TR_OWN pthread_mutex_t tr_spawn_lock TR_IS(PTHREAD_MUTEX_INITIALIZER);
#else
#define TR_LOCK(m) ((void)0)
#define TR_UNLOCK(m) ((void)0)
#endif
extern char **environ;

typedef struct {
  int fd;
  int listening;
  unsigned char *buf;
  size_t at, len;
  /* Which use of this place in the table it is, how many calls are in the
   * middle of using it, and whether it has been closed: a handle is never
   * freed, and its file is let go only when the last call has left it, so
   * that one task may close what another is reading. */
  uint32_t gen;
  int users, open;
  /* Held by the one call that is reading: what was read ahead is the
   * handle's, and two tasks may read one file or connection. */
#ifdef TR_THREADS
  pthread_mutex_t reading;
#else
  int reading;
#endif
} tr_handle;
#if defined(TR_THREADS)
#define TR_READING(h) pthread_mutex_lock(&(h)->reading)
#define TR_READ(h) pthread_mutex_unlock(&(h)->reading)
#elif defined(TR_TURNS)
#define TR_READING(h) do { while ((h)->reading) tr_turn_wait(0, "two tasks read one file or connection, and the one reading it will never finish"); (h)->reading = 1; } while (0)
#define TR_READ(h) do { (h)->reading = 0; tr_turn_tell(); } while (0)
#else
#define TR_READING(h) ((void)0)
#define TR_READ(h) ((void)0)
#endif
/* (A table that never moves, so that finding a handle takes no lock:
 * a line read by one task does not wait for a line read by another.) */
#define TR_MAX_HANDLES 65536
TR_OWN tr_handle *tr_handles[TR_MAX_HANDLES];
TR_OWN size_t tr_nhandles;

/* An error result made of a message and what the system said. */
static int64_t tr_io_err(const char *what, int code) {
  char buf[300];
  int n = code ? snprintf(buf, sizeof buf, "%s: %s", what, strerror(code)) : snprintf(buf, sizeof buf, "%s", what);
  int64_t *p = (int64_t *)tr_alloc(2, 2);
  p[0] = 1;
  p[1] = tr_text_new((int64_t)buf, n);
  return (int64_t)p;
}

static int64_t tr_handle_new(int fd, int listening) {
  static int quiet;
  TR_LOCK(&tr_handle_lock);
  /* (Writing to a connection the other end closed is an error to report,
   * not a signal that ends the program.) */
  if (!quiet) {
    signal(SIGPIPE, SIG_IGN);
    quiet = 1;
  }
  size_t at = 0;
  while (at < tr_nhandles && (tr_handles[at]->open || tr_handles[at]->users || tr_handles[at]->fd >= 0)) at++;
  if (at == TR_MAX_HANDLES) tr_die("too many files and connections are open at once (65536)");
  tr_handle *h = tr_handles[at];
  if (!h) {
    h = calloc(1, sizeof *h);
    if (!h) tr_die("out of memory");
#ifdef TR_THREADS
    pthread_mutex_init(&h->reading, 0);
#endif
  }
  h->fd = fd;
  h->listening = listening;
  h->at = h->len = 0;
  h->gen = (h->gen + 1) & 0x7ffffff;
  __atomic_store_n(&h->open, 1, __ATOMIC_RELEASE);
  __atomic_store_n(&tr_handles[at], h, __ATOMIC_RELEASE);
  if (at == tr_nhandles) __atomic_store_n(&tr_nhandles, at + 1, __ATOMIC_RELEASE);
  int64_t id = ((int64_t)h->gen << 20) | (int64_t)(at + 1);
  TR_UNLOCK(&tr_handle_lock);
  return id;
}

/* Done with a handle taken by tr_handle_use: the last to leave one that
 * was closed lets its file go. */
static void tr_handle_done(tr_handle *h) {
  if (__atomic_sub_fetch(&h->users, 1, __ATOMIC_ACQ_REL) != 0 || __atomic_load_n(&h->open, __ATOMIC_ACQUIRE)) return;
  TR_LOCK(&tr_handle_lock);
  if (!h->users && !h->open && h->fd >= 0) {
    close(h->fd);
    h->fd = -1;
    free(h->buf);
    h->buf = 0;
  }
  TR_UNLOCK(&tr_handle_lock);
}

/* The handle of that number, for one call (then tr_handle_done); null if
 * it is not open. */
static tr_handle *tr_handle_use(int64_t n) {
  size_t at = (size_t)(n & 0xfffff);
  if (n < 1 || at < 1 || at > __atomic_load_n(&tr_nhandles, __ATOMIC_ACQUIRE)) return 0;
  tr_handle *h = __atomic_load_n(&tr_handles[at - 1], __ATOMIC_ACQUIRE);
  __atomic_add_fetch(&h->users, 1, __ATOMIC_ACQ_REL);
  if (!__atomic_load_n(&h->open, __ATOMIC_ACQUIRE) || h->gen != (uint32_t)(n >> 20)) {
    tr_handle_done(h);
    return 0;
  }
  return h;
}

API int64_t tr_is_dir(int64_t pw) {
  char *path = tr_cstr(pw);
  struct stat st;
  int yes = stat(path, &st) == 0 && S_ISDIR(st.st_mode);
  tr_free_block(path);
  return yes;
}

API int64_t tr_file_size(int64_t pw) {
  char *path = tr_cstr(pw);
  struct stat st;
  int r = stat(path, &st);
  tr_free_block(path);
  return r != 0 ? tr_bad(errno == ENOENT ? "no such file:" : "cannot read", pw) : tr_ok((int64_t)st.st_size, 0);
}

/* When a file was last changed, in Unix seconds. */
API int64_t tr_file_modified(int64_t pw) {
  char *path = tr_cstr(pw);
  struct stat st;
  int r = stat(path, &st);
  tr_free_block(path);
  return r != 0 ? tr_bad(errno == ENOENT ? "no such file:" : "cannot read", pw) : tr_ok((int64_t)st.st_mtime, 0);
}

/* Makes a directory and any above it that are missing. */
API int64_t tr_make_dir(int64_t pw) {
  char *path = tr_cstr(pw);
  size_t n = strlen(path);
  int made = 0, bad = 0;
  for (size_t i = 1; i <= n && !bad; i++)
    if (path[i] == '/' || path[i] == 0) {
      char was = path[i];
      path[i] = 0;
      if (mkdir(path, 0777) == 0) made++;
      else if (errno != EEXIST) bad = errno;
      path[i] = was;
    }
  struct stat st;
  if (!bad && (stat(path, &st) != 0 || !S_ISDIR(st.st_mode))) bad = ENOTDIR;
  tr_free_block(path);
  return bad ? tr_bad("cannot make the directory", pw) : tr_ok(made, 0);
}

API int64_t tr_remove_dir(int64_t pw) {
  char *path = tr_cstr(pw);
  int r = rmdir(path);
  int code = errno;
  tr_free_block(path);
  if (r == 0) return tr_ok(1, 0);
  return tr_bad(code == ENOENT ? "no such directory:" : code == ENOTEMPTY || code == EEXIST ? "the directory is not empty:" : "cannot remove the directory", pw);
}

API int64_t tr_rename_file(int64_t aw, int64_t bw) {
  char *a = tr_cstr(aw), *b = tr_cstr(bw);
  int r = rename(a, b);
  int code = errno;
  tr_free_block(a);
  tr_free_block(b);
  return r == 0 ? tr_ok(1, 0) : tr_bad(code == ENOENT ? "no such file:" : "cannot rename", aw);
}

/* Opens a file: "r" to read, "w" to write it anew, "a" to add to its end. */
API int64_t tr_open_file(int64_t pw, int64_t mw) {
  tr_text *m = (tr_text *)mw;
  int flags = m->len == 1 && m->d[0] == 'r' ? O_RDONLY : m->len == 1 && m->d[0] == 'w' ? O_WRONLY | O_CREAT | O_TRUNC : m->len == 1 && m->d[0] == 'a' ? O_WRONLY | O_CREAT | O_APPEND : -1;
  if (flags == -1) tr_die("open: the mode is \"r\" (read), \"w\" (write anew) or \"a\" (add to the end)");
  char *path = tr_cstr(pw);
  int fd = open(path, flags | O_CLOEXEC, 0666);
  int code = errno;
  tr_free_block(path);
  if (fd < 0) return tr_bad(code == ENOENT ? "no such file:" : flags == O_RDONLY ? "cannot read" : "cannot write", pw);
  return tr_ok(tr_handle_new(fd, 0), 0);
}

#define TR_HBUF 65536

/* More into the buffer: how much, 0 at the end, -1 with errno set. */
static ssize_t tr_handle_fill(tr_handle *h) {
  if (!h->buf && !(h->buf = malloc(TR_HBUF))) tr_die("out of memory");
  if (h->at == h->len) h->at = h->len = 0;
  if (h->len == TR_HBUF) return 0;
  ssize_t got;
  tr_away();
  do got = read(h->fd, h->buf + h->len, TR_HBUF - h->len); while (got < 0 && errno == EINTR);
  int read_code = errno;
  tr_back();
  errno = read_code;
  if (got > 0) h->len += (size_t)got;
  return got;
}

static int64_t tr_read_err(int code) {
  return tr_io_err(code == EAGAIN || code == EWOULDBLOCK ? "timed out" : "cannot read", code == EAGAIN || code == EWOULDBLOCK ? 0 : code);
}

/* Up to n bytes: what is there now, waiting only if nothing is. "" at the end. */
static int64_t tr_h_read_on(tr_handle *h, int64_t n);
API int64_t tr_h_read(int64_t hn, int64_t n) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("read: the file or connection is closed", 0);
  TR_READING(h);
  int64_t r = tr_h_read_on(h, n);
  TR_READ(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_read_on(tr_handle *h, int64_t n) {
  if (n < 0) tr_die("read: the number of bytes is negative");
  if (h->at == h->len && n > 0) {
    ssize_t got = tr_handle_fill(h);
    if (got < 0) return tr_read_err(errno);
  }
  size_t have = h->len - h->at, take = (size_t)n < have ? (size_t)n : have;
  int64_t t = tr_text_new((int64_t)(h->buf ? (char *)h->buf + h->at : ""), (int64_t)take);
  h->at += take;
  return tr_ok(t, 1);
}

/* The next line with its line break; the last may have none. "" at the end. */
static int64_t tr_h_read_line_on(tr_handle *h);
API int64_t tr_h_read_line(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("read_line: the file or connection is closed", 0);
  TR_READING(h);
  int64_t r = tr_h_read_line_on(h);
  TR_READ(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_read_line_on(tr_handle *h) {
  char *long_line = 0;
  size_t n = 0;
  for (;;) {
    unsigned char *nl = h->len > h->at ? memchr(h->buf + h->at, '\n', h->len - h->at) : 0;
    size_t take = nl ? (size_t)(nl - (h->buf + h->at)) + 1 : h->len - h->at;
    if (nl && !long_line) {
      int64_t t = tr_text_new((int64_t)(h->buf + h->at), (int64_t)take);
      h->at += take;
      return tr_ok(t, 1);
    }
    /* (A line longer than the buffer, or cut by its end, is gathered.) */
    if (take) {
      long_line = realloc(long_line, n + take);
      if (!long_line) tr_die("out of memory");
      memcpy(long_line + n, h->buf + h->at, take);
      n += take;
      h->at += take;
    }
    if (nl) break;
    ssize_t got = tr_handle_fill(h);
    if (got < 0) {
      int code = errno;
      free(long_line);
      return tr_read_err(code);
    }
    if (got == 0) break;
  }
  int64_t t = tr_text_new((int64_t)(long_line ? long_line : ""), (int64_t)n);
  free(long_line);
  return tr_ok(t, 1);
}

static int64_t tr_h_write_on(tr_handle *h, int64_t tw);
API int64_t tr_h_write(int64_t hn, int64_t tw) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("write: the file or connection is closed", 0);
  int64_t r = tr_h_write_on(h, tw);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_write_on(tr_handle *h, int64_t tw) {
  tr_text *t = (tr_text *)tw;
  size_t done = 0;
  while (done < (size_t)t->len) {
    tr_away();
    ssize_t n = write(h->fd, t->d + done, (size_t)t->len - done);
    int write_code = errno;
    tr_back();
    errno = write_code;
    if (n < 0 && errno == EINTR) continue;
    if (n < 0) return tr_io_err(errno == EPIPE ? "the other end has closed" : errno == EAGAIN ? "timed out" : "cannot write", errno == EPIPE || errno == EAGAIN ? 0 : errno);
    done += (size_t)n;
  }
  return tr_ok(t->len, 0);
}

API int64_t tr_h_close(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("close: not an open file or connection", 0);
  TR_LOCK(&tr_handle_lock);
  int was = h->open;
  __atomic_store_n(&h->open, 0, __ATOMIC_RELEASE);
  TR_UNLOCK(&tr_handle_lock);
  /* (A task waiting in a read or write on it is woken with an error.) */
  if (was) shutdown(h->fd, SHUT_RDWR);
  tr_handle_done(h);
  return was ? tr_ok(1, 0) : tr_io_err("close: not an open file or connection", 0);
}

/* Moves to a place in a file, counted from its start (a negative one:
 * its end); gives the place. What was read ahead is dropped. */
static int64_t tr_h_seek_on(tr_handle *h, int64_t pos);
API int64_t tr_h_seek(int64_t hn, int64_t pos) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("seek: the file or connection is closed", 0);
  TR_READING(h);
  int64_t r = tr_h_seek_on(h, pos);
  TR_READ(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_seek_on(tr_handle *h, int64_t pos) {
  off_t at = pos < 0 ? lseek(h->fd, 0, SEEK_END) : lseek(h->fd, (off_t)pos, SEEK_SET);
  if (at < 0) return tr_io_err("cannot move in the file", errno);
  h->at = h->len = 0;
  return tr_ok((int64_t)at, 0);
}

/* Returns once what was written has reached the disk. */
static int64_t tr_h_sync_on(tr_handle *h);
API int64_t tr_h_sync(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("sync: the file or connection is closed", 0);
  int64_t r = tr_h_sync_on(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_sync_on(tr_handle *h) {
#ifdef F_FULLFSYNC
  if (fcntl(h->fd, F_FULLFSYNC) == 0) return tr_ok(1, 0);
#endif
  tr_away();
  int synced = fsync(h->fd), sync_code = errno;
  tr_back();
  return synced == 0 ? tr_ok(1, 0) : tr_io_err("cannot sync", sync_code);
}

API int64_t tr_truncate_file(int64_t pw, int64_t n) {
  if (n < 0) return tr_io_err("truncate_file: the length is negative", 0);
  char *path = tr_cstr(pw);
  int r = truncate(path, (off_t)n);
  int code = errno;
  tr_free_block(path);
  return r == 0 ? tr_ok(n, 0) : tr_io_err("cannot truncate the file", code);
}

/* What was printed so far is written out now (a server's log, a prompt). */
API int64_t tr_flush(void) {
  fflush(stdout);
  return 0;
}

/* How long a read or write on a connection may wait; 0 for ever. */
static int64_t tr_h_timeout_on(tr_handle *h, int64_t sw);
API int64_t tr_h_timeout(int64_t hn, int64_t sw) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return 0;
  int64_t r = tr_h_timeout_on(h, sw);
  tr_handle_done(h);
  return r;
}
static int64_t tr_h_timeout_on(tr_handle *h, int64_t sw) {
  double secs = tr_f(sw);
  if (!(secs >= 0)) secs = 0;
  /* (The least there is, not none; and no more than the system takes.) */
  if (secs > 0 && secs < 1e-6) secs = 1e-6;
  if (secs > 1e9) secs = 1e9;
  struct timeval tv;
  tv.tv_sec = (time_t)secs;
  tv.tv_usec = (suseconds_t)((secs - (double)tv.tv_sec) * 1e6);
  setsockopt(h->fd, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof tv);
  setsockopt(h->fd, SOL_SOCKET, SO_SNDTIMEO, &tv, sizeof tv);
  return 0;
}

static int64_t tr_tcp_open(int64_t hostw, int64_t port, int listening) {
  if (port < 0 || port > 65535) return tr_io_err("the port must be 0 to 65535", 0);
  tr_text *ht = (tr_text *)hostw;
  char *host = ht->len ? tr_cstr(hostw) : 0;
  char service[16];
  snprintf(service, sizeof service, "%d", (int)port);
  struct addrinfo hints, *found = 0;
  memset(&hints, 0, sizeof hints);
  hints.ai_socktype = SOCK_STREAM;
  hints.ai_family = AF_UNSPEC;
  if (listening) hints.ai_flags = AI_PASSIVE;
  int r = getaddrinfo(host, service, &hints, &found);
  if (r != 0) {
    char buf[300];
    snprintf(buf, sizeof buf, "cannot find the host %s: %s", host ? host : "", gai_strerror(r));
    if (host) tr_free_block(host);
    return tr_io_err(buf, 0);
  }
  int fd = -1, code = 0;
  for (struct addrinfo *a = found; a; a = a->ai_next) {
    fd = socket(a->ai_family, a->ai_socktype, a->ai_protocol);
    if (fd < 0) {
      code = errno;
      continue;
    }
    fcntl(fd, F_SETFD, FD_CLOEXEC);
    int one = 1;
    if (listening) {
      setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof one);
      if (bind(fd, a->ai_addr, a->ai_addrlen) == 0 && listen(fd, 128) == 0) break;
    } else {
      int c;
      tr_away();
      do c = connect(fd, a->ai_addr, a->ai_addrlen); while (c != 0 && errno == EINTR);
      int connect_code = errno;
      tr_back();
      errno = connect_code;
      if (c == 0) {
        setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
        break;
      }
    }
    code = errno;
    close(fd);
    fd = -1;
  }
  freeaddrinfo(found);
  if (host) tr_free_block(host);
  if (fd < 0) return tr_io_err(listening ? "cannot listen" : "cannot connect", code);
  return tr_ok(tr_handle_new(fd, listening), 0);
}

API int64_t tr_tcp_connect(int64_t hostw, int64_t port) { return tr_tcp_open(hostw, port, 0); }
/* (An empty host listens on every address of this machine.) */
API int64_t tr_tcp_listen(int64_t hostw, int64_t port) { return tr_tcp_open(hostw, port, 1); }

static int64_t tr_tcp_accept_on(tr_handle *h);
API int64_t tr_tcp_accept(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_io_err("accept: the file or connection is closed", 0);
  int64_t r = tr_tcp_accept_on(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_tcp_accept_on(tr_handle *h) {
  if (!h->listening) tr_die("accept: not a listening socket");
  int fd;
  fflush(stdout);
  /* (Waited for in short turns: closing a listener does not wake an
   * accept on every system. And the listener does not block: of several
   * tasks woken for one connection, one gets it and the rest wait on.) */
  fcntl(h->fd, F_SETFL, fcntl(h->fd, F_GETFL) | O_NONBLOCK);
again:
  for (;;) {
    struct pollfd p = { h->fd, POLLIN, 0 };
    tr_away();
    int ready = poll(&p, 1, 100);
    tr_back();
    if (!__atomic_load_n(&h->open, __ATOMIC_ACQUIRE)) return tr_io_err("accept: the listener is closed", 0);
    if (ready != 0) break;
  }
  do fd = accept(h->fd, 0, 0); while (fd < 0 && (errno == EINTR || errno == ECONNABORTED));
  /* (Another task took the connection this one was woken for.) */
  if (fd < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) goto again;
  if (fd < 0) return tr_io_err("cannot accept", errno);
  fcntl(fd, F_SETFD, FD_CLOEXEC);
  fcntl(fd, F_SETFL, fcntl(fd, F_GETFL) & ~O_NONBLOCK);
  int one = 1;
  setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof one);
  return tr_ok(tr_handle_new(fd, 0), 0);
}

static int64_t tr_addr_text(struct sockaddr_storage *a, int with_host) {
  char host[80] = "", buf[100];
  int port = 0;
  if (a->ss_family == AF_INET) {
    inet_ntop(AF_INET, &((struct sockaddr_in *)a)->sin_addr, host, sizeof host);
    port = ntohs(((struct sockaddr_in *)a)->sin_port);
  } else if (a->ss_family == AF_INET6) {
    inet_ntop(AF_INET6, &((struct sockaddr_in6 *)a)->sin6_addr, host, sizeof host);
    port = ntohs(((struct sockaddr_in6 *)a)->sin6_port);
  }
  if (!with_host) return port;
  int n = snprintf(buf, sizeof buf, a->ss_family == AF_INET6 ? "[%s]:%d" : "%s:%d", host, port);
  return tr_text_new((int64_t)buf, n);
}

/* The port a socket is on (what was chosen, after listening on port 0). */
static int64_t tr_tcp_port_on(tr_handle *h);
API int64_t tr_tcp_port(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return 0;
  int64_t r = tr_tcp_port_on(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_tcp_port_on(tr_handle *h) {
  struct sockaddr_storage a;
  socklen_t n = sizeof a;
  memset(&a, 0, sizeof a);
  if (getsockname(h->fd, (struct sockaddr *)&a, &n) != 0) return 0;
  return tr_addr_text(&a, 0);
}

/* The other end of a connection, as "address:port". */
static int64_t tr_tcp_peer_on(tr_handle *h);
API int64_t tr_tcp_peer(int64_t hn) {
  tr_handle *h = tr_handle_use(hn);
  if (!h) return tr_text_new((int64_t)"", 0);
  int64_t r = tr_tcp_peer_on(h);
  tr_handle_done(h);
  return r;
}
static int64_t tr_tcp_peer_on(tr_handle *h) {
  struct sockaddr_storage a;
  socklen_t n = sizeof a;
  memset(&a, 0, sizeof a);
  if (getpeername(h->fd, (struct sockaddr *)&a, &n) != 0) return tr_text_new((int64_t)"", 0);
  return tr_addr_text(&a, 1);
}

API int64_t tr_sleep(int64_t sw) {
  double secs = tr_f(sw);
  if (!(secs > 0)) return 0;
  /* (What was printed is seen before the wait, not after it.) */
  if (secs >= 0.05) fflush(stdout);
  struct timespec ts;
  ts.tv_sec = (time_t)secs;
  ts.tv_nsec = (long)((secs - (double)ts.tv_sec) * 1e9);
  tr_away();
  while (nanosleep(&ts, &ts) != 0 && errno == EINTR) {}
  tr_back();
  return 0;
}

static double tr_mono(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (double)ts.tv_sec + (double)ts.tv_nsec / 1e9;
}
static int64_t tr_run_proc(int64_t argsw, int64_t inputw, double within);
API int64_t tr_run_process(int64_t argsw, int64_t inputw) { return tr_run_proc(argsw, inputw, 0); }
/* The same, ended (exit code 124) once it has run for `within` seconds. */
API int64_t tr_run_process_within(int64_t argsw, int64_t inputw, int64_t sw) {
  double secs = tr_f(sw);
  return tr_run_proc(argsw, inputw, secs > 0 ? secs : 1e-9);
}

/* Runs a program (found on PATH) with these arguments, gives it `input` and
 * waits for it: [exit code, what it printed, what it wrote to stderr]. */
static int64_t tr_run_proc(int64_t argsw, int64_t inputw, double within) {
  tr_list *args = (tr_list *)argsw;
  tr_text *input = (tr_text *)inputw;
  if (args->len == 0) return tr_io_err("no program was named: the list of arguments is empty", 0);
  char **argv = calloc((size_t)args->len + 1, sizeof *argv);
  if (!argv) tr_die("out of memory");
  for (int64_t i = 0; i < args->len; i++) argv[i] = tr_cstr(args->d[i]);
  int in[2] = { -1, -1 }, out[2] = { -1, -1 }, err[2] = { -1, -1 };
  int code = 0;
  pid_t pid = -1;
  /* One at a time, and the pipes closed in any other program started: a
   * program started by another task meanwhile would hold this one's pipes
   * open, and neither would ever see its input end. */
  TR_LOCK(&tr_spawn_lock);
  if (pipe(in) != 0 || pipe(out) != 0 || pipe(err) != 0) code = errno;
  for (int i = 0; i < 2; i++) {
    if (in[i] >= 0) fcntl(in[i], F_SETFD, FD_CLOEXEC);
    if (out[i] >= 0) fcntl(out[i], F_SETFD, FD_CLOEXEC);
    if (err[i] >= 0) fcntl(err[i], F_SETFD, FD_CLOEXEC);
  }
  if (!code) {
    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_adddup2(&fa, in[0], 0);
    posix_spawn_file_actions_adddup2(&fa, out[1], 1);
    posix_spawn_file_actions_adddup2(&fa, err[1], 2);
    fflush(stdout);
    /* (With a time limit the program leads a group of its own, so that
     * what it started is ended with it.) */
    posix_spawnattr_t at;
    posix_spawnattr_init(&at);
    if (within > 0) {
      posix_spawnattr_setpgroup(&at, 0);
      posix_spawnattr_setflags(&at, POSIX_SPAWN_SETPGROUP);
    }
    code = posix_spawnp(&pid, argv[0], &fa, &at, argv, environ);
    posix_spawnattr_destroy(&at);
    posix_spawn_file_actions_destroy(&fa);
  }
  TR_UNLOCK(&tr_spawn_lock);
  for (int64_t i = 0; i < args->len; i++) tr_free_block(argv[i]);
  if (code) {
    for (int i = 0; i < 2; i++) {
      if (in[i] >= 0) close(in[i]);
      if (out[i] >= 0) close(out[i]);
      if (err[i] >= 0) close(err[i]);
    }
    char buf[300];
    tr_text *a0 = (tr_text *)args->d[0];
    snprintf(buf, sizeof buf, "cannot run %.*s", (int)(a0->len > 200 ? 200 : a0->len), a0->d);
    free(argv);
    return tr_io_err(buf, code);
  }
  free(argv);
  close(in[0]);
  close(out[1]);
  close(err[1]);
  fcntl(in[1], F_SETFL, O_NONBLOCK);
  static int quiet;
  if (!quiet) {
    signal(SIGPIPE, SIG_IGN);
    quiet = 1;
  }
  int late = 0;
  double until = within > 0 ? tr_mono() + within : 0;
  char *got[2] = { 0, 0 };
  size_t len[2] = { 0, 0 }, cap[2] = { 0, 0 }, sent = 0;
  int fds[2] = { out[0], err[0] }, inw = in[1];
  if (input->len == 0) {
    close(inw);
    inw = -1;
  }
  while (fds[0] >= 0 || fds[1] >= 0 || inw >= 0) {
    struct pollfd p[3];
    int n = 0, which[3];
    for (int i = 0; i < 2; i++)
      if (fds[i] >= 0) {
        p[n].fd = fds[i];
        p[n].events = POLLIN;
        which[n++] = i;
      }
    if (inw >= 0) {
      p[n].fd = inw;
      p[n].events = POLLOUT;
      which[n++] = 2;
    }
    int wait_ms = -1;
    if (within > 0) {
      double left = until - tr_mono();
      wait_ms = left <= 0 ? 0 : left > 2e6 ? 2000000000 : (int)(left * 1000) + 1;
    }
    tr_away();
    int ready = poll(p, (nfds_t)n, wait_ms);
    int poll_code = errno;
    tr_back();
    errno = poll_code;
    if (ready < 0) {
      if (errno == EINTR) continue;
      break;
    }
    /* (Whether or not it is still writing: one that never stops must end too.) */
    if (within > 0 && tr_mono() >= until) {
      /* Out of time: it is ended, and what it wrote so far is kept. */
      kill(-pid, SIGKILL);
      kill(pid, SIGKILL);
      late = 1;
      break;
    }
    for (int i = 0; i < n; i++) {
      if (!p[i].revents) continue;
      int w = which[i];
      if (w == 2) {
        ssize_t k = write(inw, input->d + sent, (size_t)input->len - sent);
        if (k > 0) sent += (size_t)k;
        if ((k < 0 && errno != EAGAIN && errno != EINTR) || sent == (size_t)input->len) {
          close(inw);
          inw = -1;
        }
      } else {
        if (len[w] + 65536 > cap[w]) {
          cap[w] = cap[w] ? cap[w] * 2 : 65536 * 2;
          got[w] = realloc(got[w], cap[w]);
          if (!got[w]) tr_die("out of memory");
        }
        ssize_t k = read(fds[w], got[w] + len[w], 65536);
        if (k > 0) len[w] += (size_t)k;
        else if (k == 0 || (errno != EINTR && errno != EAGAIN)) {
          close(fds[w]);
          fds[w] = -1;
        }
      }
    }
  }
  for (int i = 0; i < 2; i++)
    if (fds[i] >= 0) close(fds[i]);
  if (inw >= 0) close(inw);
  int status = 0;
  tr_away();
  while (waitpid(pid, &status, 0) < 0 && errno == EINTR) {}
  tr_back();
  char num[24];
  /* (Ended by a signal: 128 and its number, as a shell says it.) */
  int n = snprintf(num, sizeof num, "%d", late ? 124 : WIFEXITED(status) ? WEXITSTATUS(status) : 128 + WTERMSIG(status));
  int64_t parts = tr_ref_list(3);
  tr_push_own(parts, tr_text_new((int64_t)num, n));
  tr_push_own(parts, tr_text_new((int64_t)(got[0] ? got[0] : ""), (int64_t)len[0]));
  tr_push_own(parts, tr_text_new((int64_t)(got[1] ? got[1] : ""), (int64_t)len[1]));
  free(got[0]);
  free(got[1]);
  return tr_ok(parts, 1);
}
#endif

/* ---- tasks and channels ----
 *
 * A task is a function running on a thread of its own, until it returns.
 * Tasks share nothing they can change: what a task is given (the values its
 * function holds, the contexts as they were, whatever comes through a
 * channel) is marked shared first, so each side that changes it gets its
 * own copy. A channel is a queue between tasks; each thing sent is a list
 * holding one value, which lets any type through in one word.
 *
 * Tasks need threads: a built program. Channels work anywhere, but where
 * there are no tasks nothing can ever arrive, so waiting on an empty one is
 * a fault there. */
typedef struct {
#ifdef TR_THREADS
  pthread_mutex_t lock;
  pthread_cond_t arrived, room;
#endif
  int64_t *q;
  size_t head, len, cap, bound;
  int closed;
  /* How many tasks wait for something to arrive, and for room. */
  int takers, senders;
} tr_chan;
/* (In pieces that never move, so that finding a channel takes no lock.) */
#define TR_CHAN_PIECE 1024
TR_OWN tr_chan **tr_chans[4096];
TR_OWN size_t tr_nchans;
#ifdef TR_THREADS
TR_OWN pthread_mutex_t tr_task_lock TR_IS(PTHREAD_MUTEX_INITIALIZER);
TR_OWN pthread_cond_t tr_task_ended TR_IS(PTHREAD_COND_INITIALIZER);
#define TR_TLOCK() pthread_mutex_lock(&tr_task_lock)
#define TR_TUNLOCK() pthread_mutex_unlock(&tr_task_lock)
#else
#define TR_TLOCK() ((void)0)
#define TR_TUNLOCK() ((void)0)
#endif

static tr_chan *tr_chan_of(int64_t n, const char *what) {
  tr_chan *c = 0;
  if (n >= 1 && (size_t)n <= __atomic_load_n(&tr_nchans, __ATOMIC_ACQUIRE)) {
    tr_chan **piece = __atomic_load_n(&tr_chans[(n - 1) / TR_CHAN_PIECE], __ATOMIC_ACQUIRE);
    c = piece[(n - 1) % TR_CHAN_PIECE];
  }
  if (!c) {
    char buf[64];
    snprintf(buf, sizeof buf, "%s: not a channel", what);
    tr_die(buf);
  }
  return c;
}

static void tr_chans_empty(void) {
  for (size_t i = 0; i < tr_nchans; i++) {
    tr_chan *c = tr_chans[i / TR_CHAN_PIECE][i % TR_CHAN_PIECE];
    while (c->len) {
      tr_drop(c->q[c->head]);
      c->head = (c->head + 1) % c->cap;
      c->len--;
    }
  }
}

/* A channel holding at most `bound` things before a sender waits; 0 for no limit. */
API int64_t tr_chan_new(int64_t bound) {
  if (bound < 0) tr_die("chan: the limit is negative");
  tr_chan *c = calloc(1, sizeof *c);
  if (!c) tr_die("out of memory");
  c->bound = (size_t)bound;
#ifdef TR_THREADS
  pthread_mutex_init(&c->lock, 0);
  pthread_cond_init(&c->arrived, 0);
  pthread_cond_init(&c->room, 0);
#endif
  TR_TLOCK();
  size_t at = tr_nchans;
  if (at / TR_CHAN_PIECE >= 4096) tr_die("too many channels were made (4 million)");
  if (!tr_chans[at / TR_CHAN_PIECE]) {
    tr_chan **piece = calloc(TR_CHAN_PIECE, sizeof *piece);
    if (!piece) tr_die("out of memory");
    __atomic_store_n(&tr_chans[at / TR_CHAN_PIECE], piece, __ATOMIC_RELEASE);
  }
  tr_chans[at / TR_CHAN_PIECE][at % TR_CHAN_PIECE] = c;
  __atomic_store_n(&tr_nchans, at + 1, __ATOMIC_RELEASE);
  int64_t id = (int64_t)at + 1;
  TR_TUNLOCK();
  return id;
}

/* Tasks waiting on several channels at once wait here: every send and
 * close moves `tr_any_turn` on while any does. */
#ifdef TR_THREADS
TR_OWN pthread_mutex_t tr_any_lock TR_IS(PTHREAD_MUTEX_INITIALIZER);
TR_OWN pthread_cond_t tr_any_changed TR_IS(PTHREAD_COND_INITIALIZER);
TR_OWN uint64_t tr_any_turn;
TR_OWN int tr_any_waiting;
static void tr_any_wake(void) {
  if (!__atomic_load_n(&tr_any_waiting, __ATOMIC_ACQUIRE)) return;
  pthread_mutex_lock(&tr_any_lock);
  tr_any_turn++;
  pthread_cond_broadcast(&tr_any_changed);
  pthread_mutex_unlock(&tr_any_lock);
}
#else
#define tr_any_wake() ((void)0)
#endif

/* Which of the channels (a list of their numbers) has something to take,
 * waiting for one: its place in the list. -1 once `secs` (if not negative)
 * have passed; -2 when every one is closed and empty. */
API int64_t tr_chan_wait_any(int64_t idsw, int64_t secsw) {
  tr_list *ids = (tr_list *)idsw;
  double secs = tr_f(secsw);
  /* (Longer than any program runs, where a time could not hold it.) */
  if (secs > 1e9) secs = 1e9;
#ifdef TR_THREADS
  struct timespec until;
  if (secs >= 0) {
    clock_gettime(CLOCK_REALTIME, &until);
    until.tv_sec += (time_t)secs;
    until.tv_nsec += (long)((secs - (double)(time_t)secs) * 1e9);
    if (until.tv_nsec >= 1000000000L) {
      until.tv_sec++;
      until.tv_nsec -= 1000000000L;
    }
  }
  __atomic_add_fetch(&tr_any_waiting, 1, __ATOMIC_ACQ_REL);
#elif defined(TR_TURNS)
  struct timespec until = tr_turn_until(secs);
#endif
  int64_t found = -1;
  for (;;) {
#ifdef TR_THREADS
    pthread_mutex_lock(&tr_any_lock);
    uint64_t turn = tr_any_turn;
    pthread_mutex_unlock(&tr_any_lock);
#endif
    int64_t open = 0;
    for (int64_t i = 0; i < ids->len && found < 0; i++) {
      tr_chan *c = tr_chan_of(ids->d[i], "select");
#ifdef TR_THREADS
      pthread_mutex_lock(&c->lock);
#endif
      if (c->len) found = i;
      else if (!c->closed) open++;
#ifdef TR_THREADS
      pthread_mutex_unlock(&c->lock);
#endif
    }
    if (found >= 0) break;
    if (!open) {
      found = -2;
      break;
    }
#ifdef TR_THREADS
    if (secs < 0 && !tr_tasks_ever) tr_die("chan::select would wait for ever: the channels are empty and no task was ever started to send on them");
    int late = 0;
    pthread_mutex_lock(&tr_any_lock);
    while (tr_any_turn == turn && !late) {
      if (secs >= 0) late = pthread_cond_timedwait(&tr_any_changed, &tr_any_lock, &until) != 0;
      else pthread_cond_wait(&tr_any_changed, &tr_any_lock);
    }
    pthread_mutex_unlock(&tr_any_lock);
    if (late) break;
#elif defined(TR_TURNS)
    if (!tr_turn_wait(secs >= 0 ? &until : 0, "chan::select would wait for ever: the channels are empty and nothing else is running to send on them")) break;
#else
    if (secs < 0) tr_die("chan::select would wait for ever: the channels are empty and nothing else is running to send on them (there are no tasks here)");
    break;
#endif
  }
#ifdef TR_THREADS
  __atomic_sub_fetch(&tr_any_waiting, 1, __ATOMIC_ACQ_REL);
#endif
  return found;
}

/* Sends what is in `items` (a list of one). False if the channel is closed. */
API int64_t tr_chan_send(int64_t id, int64_t items) {
  tr_chan *c = tr_chan_of(id, "send");
#ifdef TR_THREADS
  tr_share(items);
  pthread_mutex_lock(&c->lock);
  /* (A short wait first without sleeping: on another core the room is
   * usually made within the time it takes to go to sleep and be woken.) */
  for (int spin = 0; spin < 64 && c->bound && c->len >= c->bound && !c->closed; spin++) {
    pthread_mutex_unlock(&c->lock);
    for (volatile int k = 0; k < 40; k++) {}
    pthread_mutex_lock(&c->lock);
  }
  while (c->bound && c->len >= c->bound && !c->closed) {
    c->senders++;
    pthread_cond_wait(&c->room, &c->lock);
    c->senders--;
  }
#elif defined(TR_TURNS)
  while (c->bound && c->len >= c->bound && !c->closed) tr_turn_wait(0, "chan::send would wait for ever: the channel is full and nothing else is running to take from it");
#else
  if (c->bound && c->len >= c->bound && !c->closed) tr_die("chan::send would wait for ever: the channel is full and nothing else is running to take from it (there are no tasks here)");
#endif
  int sent = !c->closed;
  if (sent) {
    if (c->len == c->cap) {
      size_t cap = c->cap ? c->cap * 2 : 16;
      int64_t *q = malloc(cap * sizeof *q);
      if (!q) tr_die("out of memory");
      for (size_t i = 0; i < c->len; i++) q[i] = c->q[(c->head + i) % c->cap];
      free(c->q);
      c->q = q;
      c->head = 0;
      c->cap = cap;
    }
    c->q[(c->head + c->len++) % c->cap] = tr_retain(items);
  }
#ifdef TR_THREADS
  /* (Woken only if one is waiting: waking costs a call into the system.) */
  if (c->takers) pthread_cond_signal(&c->arrived);
  pthread_mutex_unlock(&c->lock);
  tr_any_wake();
#else
  tr_turn_tell();
#endif
  return sent;
}

/* The next thing sent, as a list of one; `none` (an empty list) when the
 * channel is closed and empty, or when `secs` (if not negative) have passed. */
API int64_t tr_chan_recv(int64_t id, int64_t secsw, int64_t none) {
  tr_chan *c = tr_chan_of(id, "recv");
  double secs = tr_f(secsw);
  /* (Longer than any program runs, where a time could not hold it.) */
  if (secs > 1e9) secs = 1e9;
#ifdef TR_THREADS
  pthread_mutex_lock(&c->lock);
  if (secs >= 0) {
    struct timespec until;
    clock_gettime(CLOCK_REALTIME, &until);
    until.tv_sec += (time_t)secs;
    until.tv_nsec += (long)((secs - (double)(time_t)secs) * 1e9);
    if (until.tv_nsec >= 1000000000L) {
      until.tv_sec++;
      until.tv_nsec -= 1000000000L;
    }
    c->takers++;
    while (!c->len && !c->closed)
      if (pthread_cond_timedwait(&c->arrived, &c->lock, &until) != 0) break;
    c->takers--;
  } else if (tr_tasks_ever) {
    for (int spin = 0; spin < 64 && !c->len && !c->closed; spin++) {
      pthread_mutex_unlock(&c->lock);
      for (volatile int k = 0; k < 40; k++) {}
      pthread_mutex_lock(&c->lock);
    }
    c->takers++;
    while (!c->len && !c->closed) pthread_cond_wait(&c->arrived, &c->lock);
    c->takers--;
  }
  if (!c->len && !c->closed && secs < 0) {
    pthread_mutex_unlock(&c->lock);
    tr_die("chan::recv would wait for ever: the channel is empty and no task was ever started to send on it");
  }
#elif defined(TR_TURNS)
  if (!c->len && !c->closed) {
    struct timespec until = tr_turn_until(secs);
    while (!c->len && !c->closed)
      if (!tr_turn_wait(secs >= 0 ? &until : 0, "chan::recv would wait for ever: the channel is empty and nothing else is running to send on it")) break;
  }
#else
  if (!c->len && !c->closed && secs < 0) tr_die("chan::recv would wait for ever: the channel is empty and nothing else is running to send on it (there are no tasks here)");
#endif
  int64_t got = 0;
  if (c->len) {
    got = c->q[c->head];
    c->head = (c->head + 1) % c->cap;
    c->len--;
  }
#ifdef TR_THREADS
  if (c->senders) pthread_cond_signal(&c->room);
  pthread_mutex_unlock(&c->lock);
#else
  if (got && c->bound) tr_turn_tell();
  /* (One that only looks, in a loop, lets the others run.) */
  if (!got && secs >= 0) tr_turn_yield();
#endif
  return got ? got : tr_retain(none);
}

/* No more can be sent; what was sent can still be taken. */
API int64_t tr_chan_close(int64_t id) {
  tr_chan *c = tr_chan_of(id, "close");
#ifdef TR_THREADS
  pthread_mutex_lock(&c->lock);
  c->closed = 1;
  pthread_cond_broadcast(&c->arrived);
  pthread_cond_broadcast(&c->room);
  pthread_mutex_unlock(&c->lock);
  tr_any_wake();
#else
  c->closed = 1;
  tr_turn_tell();
#endif
  return 0;
}

/* Whether a channel is closed and has nothing left to take. */
API int64_t tr_chan_closed(int64_t id) {
  tr_chan *c = tr_chan_of(id, "closed");
#ifdef TR_THREADS
  pthread_mutex_lock(&c->lock);
  int yes = c->closed && !c->len;
  pthread_mutex_unlock(&c->lock);
  return yes;
#else
  return c->closed && !c->len;
#endif
}

/* How many things are waiting in a channel. */
API int64_t tr_chan_len(int64_t id) {
  tr_chan *c = tr_chan_of(id, "len");
#ifdef TR_THREADS
  pthread_mutex_lock(&c->lock);
  int64_t n = (int64_t)c->len;
  pthread_mutex_unlock(&c->lock);
  return n;
#else
  if (!c->len) tr_turn_yield();
  return (int64_t)c->len;
#endif
}

#ifdef TR_THREADS
typedef struct {
  int64_t fn, result;
  tr_ctx_now *ctx;
  size_t nctx;
  int done, kept; /* kept: something will ask for its result */
  tr_thread state;
} tr_task;
TR_OWN tr_task **tr_tasks;
TR_OWN size_t tr_ntasks, tr_cap_tasks;

static void *tr_task_run(void *arg) {
  tr_task *t = arg;
  tr_me = &t->state;
  stack_t ss;
  ss.ss_sp = malloc(1 << 16);
  ss.ss_size = 1 << 16;
  ss.ss_flags = 0;
  if (ss.ss_sp) sigaltstack(&ss, 0);
  for (size_t i = 0; i < t->nctx; i++) {
    tr_ctx_push(t->ctx[i].id, t->ctx[i].v, t->ctx[i].ref);
    t->state.ctxs[t->ctx[i].id]->frozen = 1;
  }
  int64_t result = tr_apply0(t->fn);
  for (size_t i = 0; i < t->nctx; i++) tr_ctx_pop();
  tr_drop(t->fn);
  /* (One nothing will ask about gave an empty list: it goes now.) */
  if (!t->kept) tr_drop(result);
  /* What this thread kept of freed blocks goes back to the system. */
  for (int c = 0; c < TR_CLASSES; c++)
    for (void *b = t->state.spare[c]; b;) {
      void *next = *(void **)b;
      free(b);
      b = next;
    }
  free(t->state.dying);
  for (size_t i = 0; i < t->state.nctxs; i++) free(t->state.ctxs[i]);
  free(t->state.ctxs);
  free(t->state.ctx_stack);
  free(t->ctx);
  pthread_mutex_lock(&tr_task_lock);
  for (size_t i = 0; i < tr_nlive; i++)
    if (tr_live[i] == &t->state) {
      tr_live[i] = tr_live[--tr_nlive];
      break;
    }
  tr_tasks_made += t->state.made;
  tr_tasks_freed += t->state.freed;
  tr_tasks_forevers += t->state.forevers;
  t->result = result;
  t->done = 1;
  int kept = t->kept;
  pthread_cond_broadcast(&tr_task_ended);
  pthread_mutex_unlock(&tr_task_lock);
  if (!kept) free(t);
  ss.ss_flags = SS_DISABLE;
  sigaltstack(&ss, 0);
  free(ss.ss_sp);
  return 0;
}
#endif

#ifdef TR_TURNS
/* A task where threads take turns (see "tasks by turns"). */
#define TR_TURN_STACK ((size_t)256 << 20)
typedef struct {
  int64_t fn, result;
  struct { int64_t id, v, ref; } *ctx;
  size_t nctx;
  int done, kept;
  tr_turn turn;
} tr_ttask;
static tr_ttask **tr_ttasks;
static size_t tr_nttasks, tr_cap_ttasks;

static void *tr_ttask_run(void *arg) {
  tr_ttask *t = arg;
  tr_turn_me = &t->turn;
  stack_t ss;
  ss.ss_sp = malloc(1 << 16);
  ss.ss_size = 1 << 16;
  ss.ss_flags = 0;
  if (ss.ss_sp) sigaltstack(&ss, 0);
  /* (Interpreted calls stop 8 MB short of the end of this stack.) */
  char here;
  if (tr_turn_host) tr_turn_host(2, t->turn.host, (int64_t)(intptr_t)&here - (int64_t)(TR_TURN_STACK - ((size_t)8 << 20)));
  pthread_mutex_lock(&tr_turn_lock);
  tr_turn_get();
  pthread_mutex_unlock(&tr_turn_lock);
  for (size_t i = 0; i < t->nctx; i++) {
    tr_ctx_push(t->ctx[i].id, t->ctx[i].v, t->ctx[i].ref);
    tr_ctxs[t->ctx[i].id]->frozen = 1;
  }
  int64_t result = tr_apply0(t->fn);
  for (size_t i = 0; i < t->nctx; i++) tr_ctx_pop();
  tr_drop(t->fn);
  if (!t->kept) tr_drop(result);
  for (size_t i = 0; i < tr_main_thread.nctxs; i++) free(tr_main_thread.ctxs[i]);
  free(tr_main_thread.ctxs);
  free(tr_main_thread.ctx_stack);
  free(t->ctx);
  fflush(stdout);
  pthread_mutex_lock(&tr_turn_lock);
  t->result = result;
  t->done = 1;
  int kept = t->kept;
  tr_turn_threads--;
  tr_turn_held = 0;
  pthread_cond_signal(&tr_turn_free);
  tr_turn_told();
  pthread_mutex_unlock(&tr_turn_lock);
  if (!kept) free(t);
  return 0;
}
#endif

/* Starts `fn` on a thread of its own. `keep` says its result will be asked
 * for with task_join; otherwise it must give an empty list. */
API int64_t tr_task_spawn(int64_t fn, int64_t keep) {
#ifdef TR_THREADS
  tr_task *t = calloc(1, sizeof *t);
  if (!t) tr_die("out of memory");
  tr_share(fn);
  t->fn = tr_retain(fn);
  t->kept = keep != 0;
  /* It sees the contexts as they are now. */
  t->ctx = malloc((tr_nctxs + 1) * sizeof *t->ctx);
  if (!t->ctx) tr_die("out of memory");
  for (size_t i = 0; i < tr_nctxs; i++)
    if (tr_ctxs[i] && tr_ctxs[i]->set) {
      if (tr_ctxs[i]->ref) {
        tr_share(tr_ctxs[i]->v);
        tr_retain(tr_ctxs[i]->v);
      }
      t->ctx[t->nctx].id = (int64_t)i;
      t->ctx[t->nctx].v = tr_ctxs[i]->v;
      t->ctx[t->nctx++].ref = tr_ctxs[i]->ref;
    }
  pthread_mutex_lock(&tr_task_lock);
  if (!tr_tasks_ever) {
    /* From here on every thread asks which it is. */
    if (!tr_me) tr_me = &tr_main_thread;
    tr_tasks_ever = 1;
    __atomic_store_n(&tr_par_active, 1, __ATOMIC_SEQ_CST);
  }
  if (tr_nlive == tr_cap_live) {
    tr_cap_live = tr_cap_live ? tr_cap_live * 2 : 16;
    tr_live = realloc(tr_live, tr_cap_live * sizeof *tr_live);
    if (!tr_live) tr_die("out of memory");
  }
  tr_live[tr_nlive++] = &t->state;
  int64_t id = 0;
  if (t->kept) {
    if (tr_ntasks == tr_cap_tasks) {
      tr_cap_tasks = tr_cap_tasks ? tr_cap_tasks * 2 : 16;
      tr_tasks = realloc(tr_tasks, tr_cap_tasks * sizeof *tr_tasks);
      if (!tr_tasks) tr_die("out of memory");
    }
    tr_tasks[tr_ntasks++] = t;
    id = (int64_t)tr_ntasks;
  }
  pthread_mutex_unlock(&tr_task_lock);
  fflush(stdout);
  pthread_attr_t at;
  pthread_attr_init(&at);
  pthread_attr_setstacksize(&at, (size_t)64 << 20);
  pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
  pthread_t th;
  int r = pthread_create(&th, &at, tr_task_run, t);
  pthread_attr_destroy(&at);
  if (r != 0) tr_die("could not start a task: the system would not give it a thread");
  return id;
#elif defined(TR_TURNS)
  tr_ttask *t = calloc(1, sizeof *t);
  if (!t) tr_die("out of memory");
  t->fn = tr_retain(fn);
  t->kept = keep != 0;
  /* It sees the contexts as they are now. */
  t->ctx = malloc((tr_nctxs + 1) * sizeof *t->ctx);
  if (!t->ctx) tr_die("out of memory");
  for (size_t i = 0; i < tr_nctxs; i++)
    if (tr_ctxs[i] && tr_ctxs[i]->set) {
      if (tr_ctxs[i]->ref) tr_retain(tr_ctxs[i]->v);
      t->ctx[t->nctx].id = (int64_t)i;
      t->ctx[t->nctx].v = tr_ctxs[i]->v;
      t->ctx[t->nctx++].ref = tr_ctxs[i]->ref;
    }
  pthread_mutex_lock(&tr_turn_lock);
  if (!tr_turns_on) {
    tr_turn_me = &tr_turn_first;
    tr_turn_held = 1;
    tr_turns_on = 1;
  }
  tr_turn_threads++;
  int64_t id = 0;
  if (t->kept) {
    if (tr_nttasks == tr_cap_ttasks) {
      tr_cap_ttasks = tr_cap_ttasks ? tr_cap_ttasks * 2 : 16;
      tr_ttasks = realloc(tr_ttasks, tr_cap_ttasks * sizeof *tr_ttasks);
      if (!tr_ttasks) tr_die("out of memory");
    }
    tr_ttasks[tr_nttasks++] = t;
    id = (int64_t)tr_nttasks;
  }
  pthread_mutex_unlock(&tr_turn_lock);
  fflush(stdout);
  pthread_attr_t at;
  pthread_attr_init(&at);
  pthread_attr_setstacksize(&at, TR_TURN_STACK);
  pthread_attr_setdetachstate(&at, PTHREAD_CREATE_DETACHED);
  pthread_t th;
  int r = pthread_create(&th, &at, tr_ttask_run, t);
  pthread_attr_destroy(&at);
  if (r != 0) tr_die("could not start a task: the system would not give it a thread");
  return id;
#else
  (void)fn;
  (void)keep;
  tr_die("there are no tasks in a browser: this program needs `caudle run` or `caudle build`");
  return 0;
#endif
}

/* Waits for a task and gives its result; `none` only carries the type. */
API int64_t tr_task_join(int64_t id, int64_t none) {
  (void)none;
#ifdef TR_THREADS
  pthread_mutex_lock(&tr_task_lock);
  tr_task *t = id >= 1 && (size_t)id <= tr_ntasks ? tr_tasks[id - 1] : 0;
  if (!t) {
    pthread_mutex_unlock(&tr_task_lock);
    tr_die("task::join: not a task, or one already joined");
  }
  while (!t->done) pthread_cond_wait(&tr_task_ended, &tr_task_lock);
  tr_tasks[id - 1] = 0;
  pthread_mutex_unlock(&tr_task_lock);
  int64_t result = t->result;
  free(t);
  return result;
#elif defined(TR_TURNS)
  tr_ttask *t = id >= 1 && (size_t)id <= tr_nttasks ? tr_ttasks[id - 1] : 0;
  if (!t) tr_die("task::join: not a task, or one already joined");
  /* (The table may move while this waits; the task does not.) */
  tr_ttasks[id - 1] = 0;
  while (!t->done) tr_turn_wait(0, "task::join would wait for ever: the task is waiting for something nothing else will do");
  int64_t result = t->result;
  free(t);
  return result;
#else
  (void)id;
  tr_die("task::join: there are no tasks in a browser");
  return 0;
#endif
}

/* Whether a task has finished (so that joining it would not wait). */
API int64_t tr_task_done(int64_t id) {
#ifdef TR_THREADS
  pthread_mutex_lock(&tr_task_lock);
  tr_task *t = id >= 1 && (size_t)id <= tr_ntasks ? tr_tasks[id - 1] : 0;
  int done = !t || t->done;
  pthread_mutex_unlock(&tr_task_lock);
  return done;
#elif defined(TR_TURNS)
  tr_ttask *t = id >= 1 && (size_t)id <= tr_nttasks ? tr_ttasks[id - 1] : 0;
  /* (One that only looks, in a loop, lets the task run.) */
  if (t && !t->done) tr_turn_yield();
  return !t || t->done;
#else
  (void)id;
  return 1;
#endif
}
