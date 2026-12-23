/* What programs built with --llvm need from the runtime above. */
COLD void rt_panic(const char *l, const char *m) { vow_panic(l, m); }
COLD void rt_overflow(const char *l) { vow_overflow(l); }
COLD void rt_divzero(const char *l) { vow_divzero(l); }
COLD void rt_oob(const char *l, int64_t i, int64_t n) { vow_oob(l, i, n); }
void *rt_alloc(uint64_t n) { return vow_alloc(n); }
void rt_free(void *p) { vow_free(p); }
typedef struct { char *ptr; int64_t len, cap; } AnyList;
void rt_grow(AnyList *a, uint64_t each) { a->cap = vow_grow(a->cap, a->len + 1, each); a->ptr = vow_realloc(a->ptr, a->cap * each); }
void rt_reserve(AnyList *a, int64_t extra, uint64_t each) {
    if (extra > INT64_MAX - a->len) vow_panic("reserve", "out of memory");
    if (extra <= a->cap - a->len) return;
    a->cap = vow_grow(a->cap, a->len + extra, each);
    a->ptr = vow_realloc(a->ptr, a->cap * each);
}
void rt_str_reserve(Str *s) { str_reserve(s, 1); }
void rt_put(Str *s, const void *p, int64_t n) { str_put(s, p, n); }
void rt_str_clone(Str *o, const Str *s) { *o = str_clone(s); }
void rt_str_add(Str *o, const Str *a, const Str *b) { *o = str_add(a, b); }
int32_t rt_str_cmp(const Str *a, const Str *b) { return str_cmp(a, b); }
void rt_quoted(Str *o, const Str *s) { show_quoted(o, s); }
void rt_show_i(Str *o, int64_t v) { show_i(o, v); }
void rt_show_u(Str *o, uint64_t v) { show_u(o, v); }
void rt_show_f(Str *o, double v) { show_f(o, v); }
void rt_show_f32(Str *o, float v) { show_f32(o, v); }
void rt_show_p(Str *o, void *p) { show_p(o, p); }
uint64_t rt_hash_bytes(uint64_t h, const Str *s) { return hash_bytes(h, s); }
void rt_start(pthread_t *t, void *(*f)(void *), void *p) { vow_start(t, f, p); }
void rt_join(uint64_t t) { pthread_join(t, 0); }
void rt_par(uint64_t n, void (*f)(void *, uint64_t, uint64_t), void *p) { vow_par(n, f, p); }
void rt_chan_retain(Chan *c) { atomic_fetch_add(&c->refs, 1); }
int32_t rt_chan_release(Chan *c) { return chan_release(c); }
int32_t rt_chan_take(Chan *c, void *o) { return chan_take(c, o); }
void rt_chan_free(Chan *c) { chan_free(c); }
void rt_shared_drop(Shared *s) { shared_drop(s); }
void rt_failed(Str *s) { fflush(stdout); fputs("error: ", stderr); vow_print(stderr, s); }
int32_t vow_main(void);
int main(int argc, char **argv) {
    vow_init(argc, argv);
    int code = vow_main();
    vow_leaks();
    fflush(stdout);
    return code;
}
