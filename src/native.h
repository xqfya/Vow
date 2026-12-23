/* ---- shared libraries: included when lib/ffi.vow opens one ---- */
#ifdef _WIN32
#include <windows.h>
#else
#include <dlfcn.h>
#endif
static void native_close(void *p) {
#ifdef _WIN32
    FreeLibrary(p);
#else
    dlclose(p);
#endif
}
/* Null on failure, with the reason in `why`. */
static void *native_open(const Str *path, Str *why) {
#define WHY(s) str_put(why, s, strlen(s))
    if (!path->len) { WHY("the path is empty"); return 0; }
    if (memchr(path->ptr, 0, path->len)) { WHY("the path contains a zero byte"); return 0; }
    char *p = c_text(path);
    void *r = 0;
#ifdef _WIN32
    wchar_t w[4096], full[4096];
    int n = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, p, -1, w, 4096);
    /* A bare name is only looked for beside the program and in Windows itself,
       never in the current folder, where anyone could have put a file. */
    bool bare = !strpbrk(p, "/\\:");
    DWORD how = LOAD_LIBRARY_SEARCH_DEFAULT_DIRS, old = 0, got = 0;
    if (n && !bare) { got = GetFullPathNameW(w, 4096, full, 0); how |= LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR; }
    if (!n || (!bare && (!got || got >= 4096))) WHY("this is not a valid path");
    else {
        SetThreadErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX, &old);
        r = LoadLibraryExW(bare ? w : full, 0, how);
        DWORD e = GetLastError();
        SetThreadErrorMode(old, 0);
        if (!r) {
            if (e == 126 || e == 2 || e == 3) WHY("it, or a library it needs, was not found");
            else if (e == 193) WHY("it is not a library this program can load");
            else { char b[48]; snprintf(b, sizeof b, "Windows error %lu", e); WHY(b); }
        }
    }
#else
    r = dlopen(p, RTLD_NOW | RTLD_LOCAL);
    if (!r) { const char *e = dlerror(); WHY(e ? e : "unknown error"); }
#endif
    free(p);
    return r;
#undef WHY
}
static void *native_symbol(void *lib, const Str *name) {
    if (!name->len || memchr(name->ptr, 0, name->len)) return 0;
    char *n = c_text(name);
#ifdef _WIN32
    void *r = (void *)GetProcAddress(lib, n);
#else
    void *r = dlsym(lib, n);
#endif
    free(n);
    return r;
}
