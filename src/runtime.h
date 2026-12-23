#include <inttypes.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define COLD __attribute__((cold, noinline, noreturn))
#define UNLIKELY(x) __builtin_expect(!!(x), 0)
#define ZERO(x) memset(&(x), 0, sizeof(x))

typedef uint8_t Unit;
typedef void *Raw;
typedef struct { uint8_t *ptr; int64_t len, cap; } Str; /* cap 0: static data */

static int vow_argc;
static char **vow_argv;

COLD static void vow_panic(const char *loc, const char *msg) {
    /* Only the first thread to panic reports it; the others wait for the end. */
    static atomic_flag dying = ATOMIC_FLAG_INIT;
    while (atomic_flag_test_and_set(&dying)) { struct timespec t = {1, 0}; nanosleep(&t, 0); }
    fflush(stdout);
    fprintf(stderr, "panic at %s: %s\n", loc, msg);
    fflush(stderr); /* without this the message is sometimes lost */
    _Exit(101);
}
COLD static void vow_overflow(const char *loc) { vow_panic(loc, "number out of range"); }
COLD static void vow_divzero(const char *loc) { vow_panic(loc, "division by zero"); }
COLD static void vow_oob(const char *loc, int64_t i, int64_t n) {
    char b[96];
    snprintf(b, sizeof b, "index %" PRId64 " is outside a length of %" PRId64, i, n);
    vow_panic(loc, b);
}

#ifdef VOW_TRACK
/* Test mode: nothing is reused, so stale or double frees are always caught. */
typedef struct { uint64_t magic, size; } Hdr;
static _Atomic int64_t vow_live;
static void *vow_alloc(size_t n) {
    Hdr *h = malloc(n + sizeof(Hdr));
    if (!h) vow_panic("allocator", "out of memory");
    h->magic = 0x11FEull; h->size = n; vow_live++;
    memset(h + 1, 0xCD, n);
    return h + 1;
}
static void vow_free(void *p) {
    if (!p) return;
    Hdr *h = (Hdr *)p - 1;
    if (h->magic != 0x11FEull) vow_panic("allocator", "MEMORY BUG: invalid or double free");
    h->magic = 0xDEADull; vow_live--;
    memset(p, 0xDD, h->size);
}
static void *vow_realloc(void *p, size_t n) {
    void *q = vow_alloc(n);
    if (p) { size_t o = ((Hdr *)p - 1)->size; memcpy(q, p, o < n ? o : n); vow_free(p); }
    return q;
}
static void vow_leaks(void) {
    fflush(stdout);
    if (vow_live) { fprintf(stderr, "MEMORY BUG: %" PRId64 " allocation(s) leaked\n", vow_live); exit(102); }
}
#else
static inline void *vow_alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (UNLIKELY(!p)) vow_panic("allocator", "out of memory");
    return p;
}
static inline void vow_free(void *p) { free(p); }
static inline void *vow_realloc(void *p, size_t n) {
    p = realloc(p, n ? n : 1);
    if (UNLIKELY(!p)) vow_panic("allocator", "out of memory");
    return p;
}
#define vow_leaks()
#endif

static inline int64_t vow_grow(int64_t cap, int64_t need, size_t elem) {
    int64_t c = cap < 4 ? 4 : cap * 2;
    if (c < need) c = need;
    if (UNLIKELY((uint64_t)c > (uint64_t)INT64_MAX / (elem ? elem : 1))) vow_panic("allocator", "out of memory");
    return c;
}

/* ---- strings ---- */
#define LIT(s, n) ((Str){(uint8_t *)(s), (n), 0})
static inline void str_drop(Str *s) { if (s->cap) vow_free(s->ptr); }
static void str_reserve(Str *s, int64_t extra) {
    if (extra <= s->cap - s->len) return;
    int64_t c = vow_grow(s->cap < 16 ? 8 : s->cap, s->len + extra, 1);
    if (s->cap) s->ptr = vow_realloc(s->ptr, c);
    else { uint8_t *p = vow_alloc(c); if (s->len) memcpy(p, s->ptr, s->len); s->ptr = p; }
    s->cap = c;
}
static inline void str_put(Str *s, const void *p, int64_t n) {
    if (!n) return;
    str_reserve(s, n);
    memcpy(s->ptr + s->len, p, n);
    s->len += n;
}
static Str str_clone(const Str *s) {
    if (!s->cap) return *s;
    Str r = {0};
    str_put(&r, s->ptr, s->len);
    return r;
}
static inline bool str_eq(const Str *a, const Str *b) { return a->len == b->len && (!a->len || !memcmp(a->ptr, b->ptr, a->len)); }
static int str_cmp(const Str *a, const Str *b) {
    int64_t n = a->len < b->len ? a->len : b->len;
    int c = n ? memcmp(a->ptr, b->ptr, n) : 0;
    return c ? c : (a->len > b->len) - (a->len < b->len);
}
static Str str_add(const Str *a, const Str *b) {
    Str r = {0};
    str_reserve(&r, a->len + b->len);
    str_put(&r, a->ptr, a->len);
    str_put(&r, b->ptr, b->len);
    return r;
}
static void show_quoted(Str *o, const Str *s) {
    str_put(o, "\"", 1);
    for (int64_t i = 0; i < s->len; i++) {
        uint8_t c = s->ptr[i];
        if (c == '\n') str_put(o, "\\n", 2);
        else { if (c == '"' || c == '\\') str_put(o, "\\", 1); str_put(o, &c, 1); }
    }
    str_put(o, "\"", 1);
}
static void show_i(Str *o, int64_t v) {
    char b[24]; int i = 24; uint64_t u = v < 0 ? -(uint64_t)v : (uint64_t)v;
    do { b[--i] = '0' + u % 10; u /= 10; } while (u);
    if (v < 0) b[--i] = '-';
    str_put(o, b + i, 24 - i);
}
static void show_u(Str *o, uint64_t u) {
    char b[24]; int i = 24;
    do { b[--i] = '0' + u % 10; u /= 10; } while (u);
    str_put(o, b + i, 24 - i);
}
static void show_p(Str *o, const void *p) {
    char b[24];
    snprintf(b, sizeof b, "0x%" PRIxPTR, (uintptr_t)p);
    str_put(o, p ? b : "null", p ? strlen(b) : 4);
}
static void show_f32(Str *o, float v) {
    char b[40];
    if (isnan(v)) { str_put(o, "nan", 3); return; }
    if (isinf(v)) { str_put(o, v < 0 ? "-inf" : "inf", v < 0 ? 4 : 3); return; }
    for (int p = 6; p <= 9; p++) { snprintf(b, sizeof b, "%.*g", p, v); if (strtof(b, 0) == v) break; }
    if (!strpbrk(b, ".e")) strcat(b, ".0");
    str_put(o, b, strlen(b));
}
static void show_f(Str *o, double v) {
    char b[40];
    if (isnan(v)) { str_put(o, "nan", 3); return; }
    if (isinf(v)) { str_put(o, v < 0 ? "-inf" : "inf", v < 0 ? 4 : 3); return; }
    for (int p = 15; p <= 17; p++) { snprintf(b, sizeof b, "%.*g", p, v); if (strtod(b, 0) == v) break; }
    if (!strpbrk(b, ".e")) strcat(b, ".0");
    str_put(o, b, strlen(b));
}

/* ---- hashing ---- */
static inline uint64_t hash_mix(uint64_t h, uint64_t v) {
    h = (h ^ v) * 0x9E3779B97F4A7C15ull;
    return h ^ (h >> 32);
}
static uint64_t hash_bytes(uint64_t h, const Str *s) {
    int64_t i = 0;
    for (; i + 8 <= s->len; i += 8) { uint64_t w; memcpy(&w, s->ptr + i, 8); h = hash_mix(h, w); }
    uint64_t w = 0;
    for (; i < s->len; i++) w = w << 8 | s->ptr[i];
    return hash_mix(hash_mix(h, w), s->len);
}

/* ---- checked arithmetic ---- */
#define INTS(X) X(I8, int8_t, 8) X(I16, int16_t, 16) X(I32, int32_t, 32) X(Int, int64_t, 64) \
                X(U8, uint8_t, 8) X(U16, uint16_t, 16) X(U32, uint32_t, 32) X(U64, uint64_t, 64)
#define OPS(N, C, B) \
    static inline C add_##N(C a, C b, const char *l) { C r; if (UNLIKELY(__builtin_add_overflow(a, b, &r))) vow_overflow(l); return r; } \
    static inline C sub_##N(C a, C b, const char *l) { C r; if (UNLIKELY(__builtin_sub_overflow(a, b, &r))) vow_overflow(l); return r; } \
    static inline C mul_##N(C a, C b, const char *l) { C r; if (UNLIKELY(__builtin_mul_overflow(a, b, &r))) vow_overflow(l); return r; } \
    static inline C div_##N(C a, C b, const char *l) { if (UNLIKELY(!b)) vow_divzero(l); if ((C)-1 < 0 && UNLIKELY(b == (C)-1)) return sub_##N(0, a, l); return a / b; } \
    static inline C rem_##N(C a, C b, const char *l) { if (UNLIKELY(!b)) vow_divzero(l); if ((C)-1 < 0 && UNLIKELY(b == (C)-1)) return 0; return a % b; } \
    static inline C wadd_##N(C a, C b) { return (C)((uint64_t)a + (uint64_t)b); } \
    static inline C wsub_##N(C a, C b) { return (C)((uint64_t)a - (uint64_t)b); } \
    static inline C wmul_##N(C a, C b) { return (C)((uint64_t)a * (uint64_t)b); } \
    static inline C shl_##N(C a, uint64_t b, const char *l) { if (UNLIKELY(b >= B)) vow_panic(l, "shift amount too large"); return (C)((uint64_t)a << b); } \
    static inline C shr_##N(C a, uint64_t b, const char *l) { if (UNLIKELY(b >= B)) vow_panic(l, "shift amount too large"); return (C)(a >> b); }
INTS(OPS)
#define CAST(T, v, loc) ({ T r_; if (UNLIKELY(__builtin_add_overflow((v), 0, &r_))) vow_overflow(loc); r_; })
#define FCAST(T, v, lo, hi, loc) ({ double d_ = (v); if (UNLIKELY(!(d_ > (lo) - 1.0 && d_ >= (lo) && d_ < (hi)))) vow_overflow(loc); (T)d_; })
#define BOUNDS(i, n, loc) do { if (UNLIKELY((uint64_t)(i) >= (uint64_t)(n))) vow_oob(loc, i, n); } while (0)

/* ---- C pointers ---- */
#define VOW_TEXT_(x) #x
#define VOW_TEXT(x) VOW_TEXT_(x)
#define VOW_SYMBOL VOW_TEXT(__USER_LABEL_PREFIX__)
#define NOT_NULL(p, loc) do { if (UNLIKELY(!(p))) vow_panic(loc, "this pointer is null"); } while (0)
static inline void *vow_aligned(void *p, size_t to, const char *loc) {
    if (UNLIKELY((uintptr_t)p % to)) vow_panic(loc, "this address is not aligned for the type it is converted to");
    return p;
}
static void *native_memory(int64_t n, size_t each) {
    if (n < 0) vow_panic("allocate", "a negative size");
    void *p = calloc(n ? n : 1, each);
    if (!p) vow_panic("allocate", "out of memory");
    return p;
}
/* What a Handle points to. */
typedef struct { _Atomic int64_t refs; void *ptr; void (*close)(void *); } Shared;
static Shared *shared_new(void *p, void *close) {
    if (!p || !close) vow_panic("own", "this pointer is null");
    Shared *s = vow_alloc(sizeof *s);
    s->refs = 1; s->ptr = p; s->close = (void (*)(void *))close;
    return s;
}
static void shared_drop(Shared *s) {
    if (!s || atomic_fetch_sub(&s->refs, 1) != 1) return;
    s->close(s->ptr);
    vow_free(s);
}

/* ---- operating system ---- */
#ifdef _WIN32
__declspec(dllimport) int __stdcall MultiByteToWideChar(unsigned, unsigned long, const char *, int, wchar_t *, int);
#endif
static bool read_all(FILE *f, Str *out) {
    char b[65536]; size_t n;
    while ((n = fread(b, 1, sizeof b, f)) > 0) str_put(out, b, n);
    return !ferror(f);
}
static FILE *open_path(const Str *p, const char *mode) {
    if (p->len && memchr(p->ptr, 0, p->len)) return NULL;
    char *c = malloc(p->len + 1);
    if (!c) return NULL;
    if (p->len) memcpy(c, p->ptr, p->len);
    c[p->len] = 0;
#ifdef _WIN32
    /* Paths are UTF-8; plain fopen would expect the old Windows code page. */
    wchar_t w[1024], m[4] = { mode[0], mode[1], 0 };
    FILE *f = MultiByteToWideChar(65001, 8, c, -1, w, 1024) ? _wfopen(w, m) : NULL;
#else
    FILE *f = fopen(c, mode);
#endif
    free(c);
    return f;
}
#ifdef _WIN32
#define LOCK_FILE(f) _lock_file(f)
#define UNLOCK_FILE(f) _unlock_file(f)
#else
#define LOCK_FILE(f) flockfile(f)
#define UNLOCK_FILE(f) funlockfile(f)
#endif
/* Whole lines only, even when several threads print. */
static void vow_print(FILE *f, const Str *s) {
    LOCK_FILE(f);
    if (s->len) fwrite(s->ptr, 1, s->len, f);
    fputc('\n', f);
    UNLOCK_FILE(f);
}

static char *c_text(const Str *s) {
    char *c = malloc(s->len + 1);
    if (!c) vow_panic("allocator", "out of memory");
    if (s->len) memcpy(c, s->ptr, s->len);
    c[s->len] = 0;
    return c;
}

/* The C environment is not thread-safe, so every use of it takes this lock. */
static pthread_mutex_t vow_env = PTHREAD_MUTEX_INITIALIZER;

/* Runs a program and waits; -1 if it could not start. */
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <process.h>
#define VOW_WINDOWS true
__declspec(dllimport) int __stdcall SetConsoleOutputCP(unsigned);
__declspec(dllimport) int __stdcall WideCharToMultiByte(unsigned, unsigned long, const wchar_t *, int, char *, int, const char *, int *);
int __cdecl __wgetmainargs(int *, wchar_t ***, wchar_t ***, int, void *);
extern int _dowildcard;
/* Vow text is UTF-8 and Windows wants UTF-16; its 8-bit functions lose letters. */
static wchar_t *win_wide(const Str *s) {
    int n = s->len ? MultiByteToWideChar(65001, 0, (char *)s->ptr, (int)s->len, 0, 0) : 0;
    wchar_t *w = malloc((n + 1) * sizeof *w);
    if (!w) vow_panic("allocator", "out of memory");
    if (n) MultiByteToWideChar(65001, 0, (char *)s->ptr, (int)s->len, w, n);
    w[n] = 0;
    return w;
}
static void win_put(Str *o, const wchar_t *w) {
    int n = WideCharToMultiByte(65001, 0, w, -1, 0, 0, 0, 0);
    if (n < 2) return;
    str_reserve(o, n);
    WideCharToMultiByte(65001, 0, w, -1, (char *)o->ptr + o->len, n, 0, 0);
    o->len += n - 1;
}
static bool vow_get_env(const Str *k, Str *out) {
    wchar_t *w = win_wide(k);
    pthread_mutex_lock(&vow_env);
    wchar_t *v = _wgetenv(w);
    if (v) win_put(out, v);
    pthread_mutex_unlock(&vow_env);
    free(w);
    return v != NULL;
}
static char *win_quote(const Str *s) {
    char *o = malloc(s->len * 2 + 3), *p = o;
    if (!o) vow_panic("allocator", "out of memory");
    int64_t slashes = 0;
    *p++ = '"';
    for (int64_t i = 0; i < s->len; i++) {
        char c = s->ptr[i];
        if (c == '"') { while (slashes-- > 0) *p++ = '\\'; *p++ = '\\'; }
        slashes = c == '\\' ? slashes + 1 : 0;
        *p++ = c;
    }
    while (slashes-- > 0) *p++ = '\\';
    *p++ = '"'; *p = 0;
    return o;
}
static int64_t vow_run(const Str *a, int64_t n) {
    if (!n) return -1;
    fflush(stdout);
    wchar_t *prog = win_wide(a), **v = calloc(n + 1, sizeof *v);
    if (!v) vow_panic("allocator", "out of memory");
    for (int64_t i = 0; i < n; i++) { char *q = win_quote(a + i); v[i] = win_wide(&(Str){ .ptr = (uint8_t *)q, .len = strlen(q) }); free(q); }
    int64_t r = _wspawnvp(_P_WAIT, prog, (const wchar_t *const *)v);
    for (int64_t i = 0; i < n; i++) free(v[i]);
    free(v); free(prog);
    return r;
}
static void vow_set_env(const Str *k, const Str *v) { wchar_t *a = win_wide(k), *b = win_wide(v); pthread_mutex_lock(&vow_env); _wputenv_s(a, b); pthread_mutex_unlock(&vow_env); free(a); free(b); }
#else
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
#define VOW_WINDOWS false
extern char **environ;
static int64_t vow_run(const Str *a, int64_t n) {
    if (!n) return -1;
    fflush(stdout);
    char **v = calloc(n + 1, sizeof *v);
    if (!v) vow_panic("allocator", "out of memory");
    for (int64_t i = 0; i < n; i++) v[i] = c_text(a + i);
    pid_t pid; int st = 0;
    pthread_mutex_lock(&vow_env);
    int64_t r = posix_spawnp(&pid, v[0], NULL, NULL, v, environ) ? -1 : 0;
    pthread_mutex_unlock(&vow_env);
    if (!r) r = waitpid(pid, &st, 0) < 0 ? -1 : WIFEXITED(st) ? WEXITSTATUS(st) : 128 + WTERMSIG(st);
    for (int64_t i = 0; i < n; i++) free(v[i]);
    free(v);
    return r;
}
static bool vow_get_env(const Str *k, Str *out) { char *c = c_text(k); pthread_mutex_lock(&vow_env); char *v = getenv(c); if (v) str_put(out, v, strlen(v)); pthread_mutex_unlock(&vow_env); free(c); return v != NULL; }
static void vow_set_env(const Str *k, const Str *v) { char *a = c_text(k), *b = c_text(v); pthread_mutex_lock(&vow_env); setenv(a, b, 1); pthread_mutex_unlock(&vow_env); free(a); free(b); }
#endif
/* A function value: its C code, what it captured, and how to free that. */
typedef struct { void *code; void *env; void (*drop)(void *); } Fn;

/* ---- threads ---- */
static void vow_start(pthread_t *t, void *(*f)(void *), void *arg) {
    pthread_attr_t a;
    pthread_attr_init(&a);
#ifndef _WIN32
    pthread_attr_setstacksize(&a, (size_t)64 << 20); /* Windows: set when linking */
#endif
    if (pthread_create(t, &a, f, arg)) vow_panic("spawn", "cannot start another thread");
    pthread_attr_destroy(&a);
}
/* How many threads a parallel loop uses: VOW_THREADS, or one per core. */
static int64_t vow_workers(void) {
    static _Atomic int64_t known;
    int64_t n = atomic_load(&known);
    if (n) return n;
    pthread_mutex_lock(&vow_env);
    char *v = getenv("VOW_THREADS");
    n = v ? atoi(v) : 0;
    pthread_mutex_unlock(&vow_env);
    if (n < 1)
#ifdef _WIN32
        n = pthread_num_processors_np();
#else
        n = sysconf(_SC_NPROCESSORS_ONLN);
#endif
    n = n < 1 ? 1 : n > 256 ? 256 : n;
    atomic_store(&known, n);
    return n;
}

/* Parallel loops: workers claim blocks of iterations until none are left. */
typedef struct {
    void (*body)(void *, uint64_t, uint64_t);
    void *env;
    uint64_t n, step;
    _Atomic uint64_t next;
} Par;
static _Thread_local bool vow_inside;
static void *par_work(void *p) {
    Par *w = p;
    vow_inside = true;
    for (;;) {
        uint64_t a = atomic_fetch_add(&w->next, w->step);
        if (a >= w->n) break;
        w->body(w->env, a, w->n - a < w->step ? w->n : a + w->step);
    }
    vow_inside = false;
    return 0;
}
static void vow_par(uint64_t n, void (*body)(void *, uint64_t, uint64_t), void *env) {
    uint64_t w = vow_workers();
    if (w > n) w = n;
    /* A parallel loop inside another one runs on the thread it is on. */
    if (w < 2 || vow_inside) { if (n) body(env, 0, n); return; }
    Par p = { body, env, n, n / (w * 8) + 1 };
    pthread_t t[256];
    for (uint64_t i = 1; i < w; i++) vow_start(&t[i], par_work, &p);
    par_work(&p);
    for (uint64_t i = 1; i < w; i++) pthread_join(t[i], 0);
}

/* Channels: a locked ring buffer that grows up to its limit. */
typedef struct {
    pthread_mutex_t lock;
    pthread_cond_t filled, drained;
    _Atomic int64_t refs;
    int64_t limit, cap, head, len;
    size_t elem;
    bool closed;
    char *buf;
} Chan;
static Chan *chan_new(size_t elem, int64_t limit) {
    if (limit < 1) vow_panic("channel", "a channel needs room for at least one value");
    Chan *c = vow_alloc(sizeof *c);
    memset(c, 0, sizeof *c);
    pthread_mutex_init(&c->lock, 0);
    pthread_cond_init(&c->filled, 0);
    pthread_cond_init(&c->drained, 0);
    c->refs = 1; c->limit = limit; c->elem = elem;
    return c;
}
static void chan_send(Chan *c, const void *v) {
    pthread_mutex_lock(&c->lock);
    while (c->len == c->limit && !c->closed) pthread_cond_wait(&c->drained, &c->lock);
    if (c->closed) vow_panic("send", "the channel is closed");
    if (c->len == c->cap) {
        int64_t cap = vow_grow(c->cap, c->len + 1, c->elem);
        if (cap > c->limit) cap = c->limit;
        char *b = vow_alloc(cap * c->elem);
        for (int64_t i = 0; i < c->len; i++) memcpy(b + i * c->elem, c->buf + (c->head + i) % c->cap * c->elem, c->elem);
        vow_free(c->buf);
        c->buf = b; c->cap = cap; c->head = 0;
    }
    memcpy(c->buf + (c->head + c->len) % c->cap * c->elem, v, c->elem);
    c->len++;
    pthread_cond_signal(&c->filled);
    pthread_mutex_unlock(&c->lock);
}
static bool chan_take(Chan *c, void *out) {
    if (!c->len) return false;
    memcpy(out, c->buf + c->head * c->elem, c->elem);
    c->head = (c->head + 1) % c->cap;
    c->len--;
    return true;
}
/* False once the channel is closed and empty. */
static bool chan_receive(Chan *c, void *out) {
    pthread_mutex_lock(&c->lock);
    while (!c->len && !c->closed) pthread_cond_wait(&c->filled, &c->lock);
    bool ok = chan_take(c, out);
    pthread_cond_signal(&c->drained);
    pthread_mutex_unlock(&c->lock);
    return ok;
}
static void chan_close(Chan *c) {
    pthread_mutex_lock(&c->lock);
    c->closed = true;
    pthread_cond_broadcast(&c->filled);
    pthread_cond_broadcast(&c->drained);
    pthread_mutex_unlock(&c->lock);
}
static bool chan_release(Chan *c) { return atomic_fetch_sub(&c->refs, 1) == 1; }
static void chan_free(Chan *c) {
    pthread_mutex_destroy(&c->lock);
    pthread_cond_destroy(&c->filled);
    pthread_cond_destroy(&c->drained);
    vow_free(c->buf);
    vow_free(c);
}

static void vow_init(int argc, char **argv) {
    vow_argc = argc; vow_argv = argv;
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
    SetConsoleOutputCP(65001);
    wchar_t **w, **e;
    struct { int mode; } start = {0};
    __wgetmainargs(&argc, &w, &e, _dowildcard, &start);
    vow_argc = argc;
    vow_argv = calloc(argc + 1, sizeof *vow_argv);
    if (!vow_argv) vow_panic("allocator", "out of memory");
    for (int i = 0; i < argc; i++) {
        int n = WideCharToMultiByte(65001, 0, w[i], -1, 0, 0, 0, 0);
        vow_argv[i] = malloc(n + 1);
        if (!vow_argv[i]) vow_panic("allocator", "out of memory");
        vow_argv[i][0] = 0;
        WideCharToMultiByte(65001, 0, w[i], -1, vow_argv[i], n, 0, 0);
    }
#endif
}
