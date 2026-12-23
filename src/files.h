/* ---- folders, and input and output byte for byte: lib/files.vow ---- */
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <io.h>
#include <fcntl.h>
static wchar_t *dir_wide(const Str *s) {
    int n = s->len ? MultiByteToWideChar(CP_UTF8, 0, (char *)s->ptr, (int)s->len, 0, 0) : 0;
    wchar_t *w = malloc((n + 1) * sizeof *w);
    if (!w) vow_panic("allocator", "out of memory");
    if (n) MultiByteToWideChar(CP_UTF8, 0, (char *)s->ptr, (int)s->len, w, n);
    w[n] = 0;
    return w;
}
static bool dir_make(const Str *p) {
    wchar_t *w = dir_wide(p);
    bool ok = CreateDirectoryW(w, 0) || GetLastError() == ERROR_ALREADY_EXISTS;
    free(w);
    return ok;
}
static bool dir_remove(const Str *p) {
    wchar_t *w = dir_wide(p);
    bool ok = RemoveDirectoryW(w);
    free(w);
    return ok;
}
static bool dir_move(const Str *a, const Str *b) {
    wchar_t *x = dir_wide(a), *y = dir_wide(b);
    bool ok = MoveFileExW(x, y, MOVEFILE_REPLACE_EXISTING);
    free(x); free(y);
    return ok;
}
static int64_t dir_size(const Str *p) {
    wchar_t *w = dir_wide(p);
    WIN32_FILE_ATTRIBUTE_DATA d;
    bool ok = GetFileAttributesExW(w, GetFileExInfoStandard, &d) && !(d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY);
    free(w);
    return ok ? (int64_t)d.nFileSizeHigh << 32 | d.nFileSizeLow : -1;
}
static bool dir_exists(const Str *p) {
    wchar_t *w = dir_wide(p);
    DWORD a = GetFileAttributesW(w);
    free(w);
    return a != INVALID_FILE_ATTRIBUTES && (a & FILE_ATTRIBUTE_DIRECTORY);
}
/* Git marks its files read-only, and those cannot be deleted as they are. */
static void dir_writable(const Str *p) {
    wchar_t *w = dir_wide(p);
    SetFileAttributesW(w, FILE_ATTRIBUTE_NORMAL);
    free(w);
}
/* Names in a folder, one per line; folders end in a slash. */
static bool dir_list(const Str *p, Str *out) {
    Str q = {0};
    str_put(&q, p->ptr, p->len); str_put(&q, "/*", 2);
    wchar_t *w = dir_wide(&q);
    str_drop(&q);
    WIN32_FIND_DATAW d;
    HANDLE h = FindFirstFileW(w, &d);
    free(w);
    if (h == INVALID_HANDLE_VALUE) return false;
    do {
        if (!wcscmp(d.cFileName, L".") || !wcscmp(d.cFileName, L"..")) continue;
        char b[1100];
        int n = WideCharToMultiByte(CP_UTF8, 0, d.cFileName, -1, b, sizeof b, 0, 0);
        if (n > 1) str_put(out, b, n - 1);
        if (d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) str_put(out, "/", 1);
        str_put(out, "\n", 1);
    } while (FindNextFileW(h, &d));
    FindClose(h);
    return true;
}
#else
#include <dirent.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#include <errno.h>
static bool dir_make(const Str *p) {
    char *c = c_text(p);
    struct stat s;
    bool ok = !mkdir(c, 0777) || (!stat(c, &s) && S_ISDIR(s.st_mode));
    free(c);
    return ok;
}
/* A link to a folder is removed itself, as on Windows. */
static bool dir_remove(const Str *p) {
    char *c = c_text(p);
    struct stat s;
    bool ok = !lstat(c, &s) && (S_ISLNK(s.st_mode) ? !unlink(c) : !rmdir(c));
    free(c);
    return ok;
}
static bool dir_move(const Str *a, const Str *b) {
    char *x = c_text(a), *y = c_text(b);
    bool ok = !rename(x, y);
    free(x); free(y);
    return ok;
}
static int64_t dir_size(const Str *p) {
    char *c = c_text(p);
    struct stat s;
    bool ok = !stat(c, &s) && !S_ISDIR(s.st_mode);
    free(c);
    return ok ? (int64_t)s.st_size : -1;
}
static bool dir_exists(const Str *p) {
    char *c = c_text(p);
    struct stat s;
    bool ok = !stat(c, &s) && S_ISDIR(s.st_mode);
    free(c);
    return ok;
}
static void dir_writable(const Str *p) { (void)p; }
static bool dir_list(const Str *p, Str *out) {
    char *c = c_text(p);
    DIR *d = opendir(c);
    if (!d) { free(c); return false; }
    struct dirent *e;
    while ((e = readdir(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        str_put(out, e->d_name, strlen(e->d_name));
        /* Links count as files, so that nobody follows one by accident. */
        struct stat s;
        if (!fstatat(dirfd(d), e->d_name, &s, AT_SYMLINK_NOFOLLOW) && S_ISDIR(s.st_mode)) str_put(out, "/", 1);
        str_put(out, "\n", 1);
    }
    closedir(d);
    free(c);
    return true;
}
#endif
/* The system and processor this program is for. */
#ifdef _WIN32
#define DIR_OS "windows"
#elif defined __APPLE__
#define DIR_OS "macos"
#else
#define DIR_OS "linux"
#endif
#if defined __x86_64__
#define DIR_CPU "-x86_64"
#elif defined __aarch64__
#define DIR_CPU "-aarch64"
#else
#define DIR_CPU ""
#endif
static bool dir_read(int64_t n, Str *out) {
#ifdef _WIN32
    static bool ready;
    if (!ready) { ready = true; _setmode(_fileno(stdin), _O_BINARY); }
#endif
    char b[4096];
    while (n > 0) {
        size_t got = fread(b, 1, n < 4096 ? n : 4096, stdin);
        if (!got) return false;
        str_put(out, b, got);
        n -= got;
    }
    return true;
}
static void dir_write(const Str *s) { if (s->len) fwrite(s->ptr, 1, s->len, stdout); fflush(stdout); }
