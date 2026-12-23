/* Random bytes, hidden input and private files. Only programs that use them. */
#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
BOOLEAN NTAPI SystemFunction036(void *, ULONG); /* RtlGenRandom */
static bool secret_random(void *p, int64_t n) {
    for (uint8_t *b = p; n > 0; b += 65536, n -= 65536)
        if (!SystemFunction036(b, n < 65536 ? (ULONG)n : 65536)) return false;
    return true;
}
static bool secret_ask(const Str *label, Str *out) {
    HANDLE in = GetStdHandle(STD_INPUT_HANDLE);
    DWORD mode, n = 0;
    wchar_t w[1024];
    if (!GetConsoleMode(in, &mode)) return false;
    fflush(stdout);
    if (label->len) fwrite(label->ptr, 1, label->len, stderr);
    fflush(stderr);
    SetConsoleMode(in, (mode | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT) & ~ENABLE_ECHO_INPUT);
    bool ok = ReadConsoleW(in, w, 1024, &n, 0) && n;
    SetConsoleMode(in, mode);
    fputc('\n', stderr);
    while (n && (w[n - 1] == '\n' || w[n - 1] == '\r')) n--;
    for (DWORD i = 0; i < n; i++) if (w[i] == 26) ok = false; /* Ctrl+Z */
    char b[4096];
    int len = ok && n ? WideCharToMultiByte(CP_UTF8, 0, w, n, b, sizeof b, 0, 0) : 0;
    if (len) str_put(out, b, len);
    SecureZeroMemory(w, sizeof w);
    SecureZeroMemory(b, sizeof b);
    return ok;
}
static bool secret_path(Str *out) {
    wchar_t w[4096]; char b[12288];
    DWORD n = GetModuleFileNameW(0, w, 4096);
    int len = n && n < 4096 ? WideCharToMultiByte(CP_UTF8, 0, w, n, b, sizeof b, 0, 0) : 0;
    if (len) str_put(out, b, len);
    return len > 0;
}
static bool secret_write(const Str *path, const Str *data) {
    wchar_t *w = win_wide(path);
    HANDLE f = CreateFileW(w, GENERIC_WRITE, 0, 0, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, 0);
    free(w);
    if (f == INVALID_HANDLE_VALUE) return false;
    bool ok = true;
    for (int64_t at = 0; ok && at < data->len;) {
        int64_t left = data->len - at;
        DWORD n = 0;
        ok = WriteFile(f, data->ptr + at, left < 1 << 30 ? (DWORD)left : 1 << 30, &n, 0) && n;
        at += n;
    }
    return CloseHandle(f) && ok;
}
/* Closing the terminal ends the other program first; this one still tidies up. */
static BOOL WINAPI secret_signal(DWORD kind) {
    if (kind != CTRL_C_EVENT && kind != CTRL_BREAK_EVENT) Sleep(4000);
    return TRUE;
}
static int64_t secret_run(const Str *a, int64_t n) {
    SetConsoleCtrlHandler(secret_signal, TRUE);
    int64_t r = vow_run(a, n);
    SetConsoleCtrlHandler(secret_signal, FALSE);
    return r;
}
#else
#include <fcntl.h>
#include <signal.h>
#include <sys/stat.h>
#include <termios.h>
#ifdef __APPLE__
#include <mach-o/dyld.h>
#endif
static bool secret_random(void *p, int64_t n) {
    FILE *f = fopen("/dev/urandom", "rb");
    if (!f) return false;
    bool ok = fread(p, 1, n, f) == (size_t)n;
    fclose(f);
    return ok;
}
static bool secret_ask(const Str *label, Str *out) {
    struct termios old, quiet;
    if (tcgetattr(0, &old)) return false;
    fflush(stdout);
    if (label->len) fwrite(label->ptr, 1, label->len, stderr);
    fflush(stderr);
    quiet = old;
    quiet.c_lflag &= ~(tcflag_t)ECHO;
    tcsetattr(0, TCSAFLUSH, &quiet);
    int c, any = 0;
    while ((c = getchar()) != EOF && c != '\n') { uint8_t b = c; any = 1; str_put(out, &b, 1); }
    tcsetattr(0, TCSAFLUSH, &old);
    fputc('\n', stderr);
    return any || c == '\n';
}
static bool secret_path(Str *out) {
    char b[4096];
#ifdef __APPLE__
    uint32_t size = sizeof b;
    ssize_t n = _NSGetExecutablePath(b, &size) ? 0 : (ssize_t)strlen(b);
#else
    ssize_t n = readlink("/proc/self/exe", b, sizeof b);
#endif
    if (n > 0) str_put(out, b, n);
    return n > 0;
}
static bool secret_write(const Str *path, const Str *data) {
    char *c = c_text(path);
    int d = open(c, O_WRONLY | O_CREAT | O_EXCL, 0700);
    free(c);
    if (d < 0) return false;
    FILE *f = fdopen(d, "wb");
    bool ok = fwrite(data->ptr, 1, data->len, f) == (size_t)data->len;
    return fclose(f) == 0 && ok;
}
static void secret_signal(int kind) { (void)kind; }
static int64_t secret_run(const Str *a, int64_t n) {
    void (*i)(int) = signal(SIGINT, secret_signal), (*t)(int) = signal(SIGTERM, secret_signal);
    int64_t r = vow_run(a, n);
    signal(SIGINT, i); signal(SIGTERM, t);
    return r;
}
#endif
