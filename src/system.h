/* Networking, processes and windows. Only programs that use them get this. */
#define VOW_SYSTEM
#ifdef _WIN32
#undef _WIN32_WINNT
#undef WINVER
#define _WIN32_WINNT 0x0A00
#define WINVER 0x0A00
#undef NTDDI_VERSION
#define NTDDI_VERSION 0x0A000006
#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
#include <windows.h>
#include <objidl.h>
#include <objbase.h>
#include <winhttp.h>
#include <wincrypt.h>
#include <shellapi.h>
#define Unit GpUnitKind /* Vow has its own Unit */
#include <gdiplus.h>
#include <wincodec.h>
#undef Unit

static wchar_t *sys_wide(const Str *s) {
    int n = s->len ? MultiByteToWideChar(CP_UTF8, 0, (char *)s->ptr, (int)s->len, 0, 0) : 0;
    wchar_t *w = malloc((n + 1) * sizeof *w);
    if (!w) vow_panic("allocator", "out of memory");
    if (n) MultiByteToWideChar(CP_UTF8, 0, (char *)s->ptr, (int)s->len, w, n);
    w[n] = 0;
    return w;
}
static void sys_put_wide(Str *o, const wchar_t *w, int len) {
    int n = len ? WideCharToMultiByte(CP_UTF8, 0, w, len, 0, 0, 0, 0) : 0;
    if (n < 1) return;
    str_reserve(o, n);
    WideCharToMultiByte(CP_UTF8, 0, w, len, (char *)o->ptr + o->len, n, 0, 0);
    o->len += n;
}

/* ---- network ---- */
static HINTERNET sys_net;
static void sys_net_open(void) {
    sys_net = WinHttpOpen(L"vow-launcher", WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, 0, 0, 0);
    if (!sys_net) return;
    WinHttpSetTimeouts(sys_net, 15000, 15000, 30000, 60000);
    DWORD zip = 3, h2 = 1;
    WinHttpSetOption(sys_net, 118, &zip, sizeof zip); /* unpack gzip */
    WinHttpSetOption(sys_net, 133, &h2, sizeof h2);   /* HTTP/2 */
}
/* The HTTP status, or 0 if there was no complete answer. HTTPS only, except
   to this computer itself. */
static int64_t sys_http(const Str *method, const Str *url, const Str *headers, const Str *body, Str *out) {
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, sys_net_open);
    wchar_t *u = sys_wide(url), *m = sys_wide(method), *h = sys_wide(headers), host[256];
    URL_COMPONENTS c = { .dwStructSize = sizeof c, .lpszHostName = host, .dwHostNameLength = 256, .dwUrlPathLength = 1, .dwExtraInfoLength = 1 };
    HINTERNET con = 0, req = 0;
    DWORD status = 0, size = sizeof status, n = 0;
    int64_t before = out->len;
    bool ok = sys_net && WinHttpCrackUrl(u, 0, 0, &c);
    bool tls = ok && c.nScheme == INTERNET_SCHEME_HTTPS;
    if (ok && !tls && wcscmp(host, L"127.0.0.1")) ok = false;
    if (ok) ok = (con = WinHttpConnect(sys_net, host, c.nPort, 0)) != 0;
    if (ok) ok = (req = WinHttpOpenRequest(con, m, c.lpszUrlPath, 0, 0, 0, tls ? WINHTTP_FLAG_SECURE : 0)) != 0;
    if (ok) ok = WinHttpSendRequest(req, headers->len ? h : 0, headers->len ? -1 : 0, body->len ? body->ptr : 0, (DWORD)body->len, (DWORD)body->len, 0);
    if (ok) ok = WinHttpReceiveResponse(req, 0);
    if (ok) ok = WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, 0, &status, &size, 0);
    while (ok) {
        str_reserve(out, 65536);
        ok = WinHttpReadData(req, out->ptr + out->len, 65536, &n);
        if (!ok || !n) break;
        out->len += n;
        if (out->len - before > (int64_t)1 << 30) ok = false;
    }
    if (req) WinHttpCloseHandle(req);
    if (con) WinHttpCloseHandle(con);
    free(u); free(m); free(h);
    if (!ok) { out->len = before; return 0; }
    return status;
}

/* ---- files ---- */
/* Encrypts for this Windows user, or undoes it. */
static bool sys_protect(const Str *in, Str *out, bool lock) {
    DATA_BLOB a = { (DWORD)in->len, in->ptr }, b = {0};
    bool ok = lock ? CryptProtectData(&a, L"Vow", 0, 0, 0, CRYPTPROTECT_UI_FORBIDDEN, &b) : CryptUnprotectData(&a, 0, 0, 0, 0, CRYPTPROTECT_UI_FORBIDDEN, &b);
    if (ok) { str_put(out, b.pbData, b.cbData); SecureZeroMemory(b.pbData, b.cbData); LocalFree(b.pbData); }
    return ok;
}
static bool sys_open(const Str *s) {
    wchar_t *w = sys_wide(s);
    bool ok = (INT_PTR)ShellExecuteW(0, L"open", w, 0, 0, SW_SHOWNORMAL) > 32;
    free(w);
    return ok;
}

/* ---- processes ---- */
/* Starts a program without waiting, its output going to a file. 0 on failure. */
static int64_t sys_start(const Str *a, int64_t n, const Str *dir, const Str *log) {
    if (!n) return 0;
    Str line = {0};
    for (int64_t i = 0; i < n; i++) {
        char *q = win_quote(a + i);
        if (i) str_put(&line, " ", 1);
        str_put(&line, q, strlen(q));
        free(q);
    }
    wchar_t *l = sys_wide(&line), *d = sys_wide(dir), *f = sys_wide(log);
    str_drop(&line);
    SECURITY_ATTRIBUTES sa = { sizeof sa, 0, TRUE };
    HANDLE h = CreateFileW(f, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, &sa, CREATE_ALWAYS, 0, 0);
    STARTUPINFOW s = { .cb = sizeof s, .dwFlags = STARTF_USESTDHANDLES, .hStdOutput = h, .hStdError = h };
    PROCESS_INFORMATION p = {0};
    bool ok = h != INVALID_HANDLE_VALUE && CreateProcessW(0, l, 0, 0, TRUE, CREATE_NO_WINDOW, 0, d, &s, &p);
    if (h != INVALID_HANDLE_VALUE) CloseHandle(h);
    if (ok) CloseHandle(p.hThread);
    free(l); free(d); free(f);
    return ok ? (int64_t)(intptr_t)p.hProcess : 0;
}
/* The exit code, or -1 while it runs. */
static int64_t sys_exit_code(int64_t p) {
    DWORD c = 0;
    if (WaitForSingleObject((HANDLE)(intptr_t)p, 0) == WAIT_TIMEOUT) return -1;
    return GetExitCodeProcess((HANDLE)(intptr_t)p, &c) ? c : 0;
}

/* ---- the window ---- */
typedef struct { int64_t kind, x, y; wchar_t ch; } SysEvent;
static struct {
    HWND w; double scale; int cw, ch;
    SysEvent q[256]; int head, len;
    GpGraphics *g; COLORREF back; HDC dc; HBITMAP dib;
} sys;
static void sys_event(int64_t kind, int64_t x, int64_t y, wchar_t ch) {
    if (sys.len && kind == 3 && sys.q[(sys.head + sys.len - 1) % 256].kind == 3) sys.len--; /* only the last move matters */
    if (sys.len == 256) return;
    sys.q[(sys.head + sys.len++) % 256] = (SysEvent){ kind, x, y, ch };
}
static LRESULT CALLBACK sys_proc(HWND w, UINT m, WPARAM a, LPARAM b) {
    int64_t x = (int64_t)((short)LOWORD(b) / sys.scale), y = (int64_t)((short)HIWORD(b) / sys.scale);
    switch (m) {
    case WM_LBUTTONDOWN: SetCapture(w); sys_event(1, x, y, 0); return 0;
    case WM_LBUTTONUP: ReleaseCapture(); sys_event(2, x, y, 0); return 0;
    case WM_MOUSEMOVE: sys_event(3, x, y, 0); return 0;
    case WM_MOUSEWHEEL: sys_event(4, 0, (short)HIWORD(a), 0); return 0;
    case WM_CHAR: sys_event(5, 0, 0, (wchar_t)a); return 0;
    case WM_KEYDOWN: sys_event(6, a, GetKeyState(VK_CONTROL) < 0, 0); return 0;
    case WM_SIZE: sys_event(7, 0, 0, 0); return 0;
    case WM_CLOSE: sys_event(8, 0, 0, 0); return 0;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: { PAINTSTRUCT p; HDC d = BeginPaint(w, &p); RECT r, e;
        GetClientRect(w, &r);
        if (sys.dc) BitBlt(d, 0, 0, sys.cw, sys.ch, sys.dc, 0, 0, SRCCOPY);
        /* Only what the picture does not cover, or the window would flash. */
        HBRUSH b = CreateSolidBrush(sys.back);
        e = r; e.left = sys.cw; if (e.left < e.right) FillRect(d, &e, b);
        e = r; e.top = sys.ch; if (e.top < e.bottom) FillRect(d, &e, b);
        DeleteObject(b); EndPaint(w, &p); return 0; }
    case WM_DPICHANGED: { RECT *r = (RECT *)b; sys.scale = HIWORD(a) / 96.0; SetWindowPos(w, 0, r->left, r->top, r->right - r->left, r->bottom - r->top, SWP_NOZORDER); return 0; }
    case WM_GETMINMAXINFO: { MINMAXINFO *i = (MINMAXINFO *)b; i->ptMinTrackSize.x = 860 * sys.scale; i->ptMinTrackSize.y = 560 * sys.scale; return 0; }
    }
    return DefWindowProcW(w, m, a, b);
}
static bool sys_window(const Str *title, int64_t w, int64_t h, const Str *png) {
    if (sys.w) return false;
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    ULONG_PTR tok; GdiplusStartupInput in = { .GdiplusVersion = 1 };
    if (GdiplusStartup(&tok, &in, 0)) return false;
    sys.scale = GetDpiForSystem() / 96.0;
    HICON icon = png->len ? CreateIconFromResourceEx(png->ptr, png->len, TRUE, 0x30000, 0, 0, 0) : 0;
    WNDCLASSW c = { .lpfnWndProc = sys_proc, .hInstance = GetModuleHandleW(0), .hCursor = LoadCursorW(0, (LPCWSTR)IDC_ARROW), .hIcon = icon, .lpszClassName = L"VowWindow" };
    RegisterClassW(&c);
    wchar_t *t = sys_wide(title);
    RECT r = { 0, 0, w * sys.scale, h * sys.scale };
    AdjustWindowRectExForDpi(&r, WS_OVERLAPPEDWINDOW, FALSE, 0, GetDpiForSystem());
    sys.w = CreateWindowExW(0, c.lpszClassName, t, WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, 0, 0, c.hInstance, 0);
    free(t);
    if (!sys.w) return false;
    BOOL dark = TRUE;
    HMODULE dwm = LoadLibraryW(L"dwmapi.dll");
    if (dwm) { HRESULT (WINAPI *f)(HWND, DWORD, void *, DWORD) = (void *)GetProcAddress(dwm, "DwmSetWindowAttribute"); if (f) f(sys.w, 20, &dark, sizeof dark); }
    ShowWindow(sys.w, SW_SHOWNORMAL);
    return true;
}
static bool sys_poll(int64_t ms, int64_t *kind, int64_t *x, int64_t *y, Str *text) {
    MSG m;
    if (!sys.len) MsgWaitForMultipleObjects(0, 0, FALSE, ms < 0 ? 0 : (DWORD)ms, QS_ALLINPUT);
    while (PeekMessageW(&m, 0, 0, 0, PM_REMOVE)) { TranslateMessage(&m); DispatchMessageW(&m); }
    if (!sys.len) return false;
    SysEvent e = sys.q[sys.head];
    sys.head = (sys.head + 1) % 256; sys.len--;
    *kind = e.kind; *x = e.x; *y = e.y;
    if (e.ch) sys_put_wide(text, &e.ch, 1);
    return true;
}
/* Starts a frame; everything after draws into memory until sys_show. */
static bool sys_frame(int64_t *w, int64_t *h, int64_t color) {
    RECT r;
    if (!sys.w || !GetClientRect(sys.w, &r) || r.right < 1 || r.bottom < 1) return false;
    if (r.right != sys.cw || r.bottom != sys.ch || !sys.dc) {
        if (sys.g) GdipDeleteGraphics(sys.g);
        if (sys.dc) { DeleteDC(sys.dc); DeleteObject(sys.dib); }
        BITMAPINFO b = { .bmiHeader = { sizeof b.bmiHeader, r.right, -r.bottom, 1, 32 } };
        void *bits;
        sys.dc = CreateCompatibleDC(0);
        sys.dib = CreateDIBSection(sys.dc, &b, 0, &bits, 0, 0);
        SelectObject(sys.dc, sys.dib);
        sys.cw = r.right; sys.ch = r.bottom; sys.g = 0;
        if (GdipCreateFromHDC(sys.dc, &sys.g)) { sys.g = 0; return false; }
        GdipSetSmoothingMode(sys.g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(sys.g, PixelOffsetModeHalf);
        GdipSetTextRenderingHint(sys.g, TextRenderingHintAntiAliasGridFit);
    }
    GdipResetClip(sys.g);
    GdipResetWorldTransform(sys.g);
    GdipScaleWorldTransform(sys.g, sys.scale, sys.scale, MatrixOrderPrepend);
    sys.back = RGB(color >> 16 & 255, color >> 8 & 255, color & 255);
    GdipGraphicsClear(sys.g, 0xFF000000u | (ARGB)color);
    *w = r.right / sys.scale; *h = r.bottom / sys.scale;
    return true;
}
static void sys_show(void) { if (sys.g) { GdipFlush(sys.g, FlushIntentionSync); InvalidateRect(sys.w, 0, FALSE); UpdateWindow(sys.w); } }
static void sys_rect(int64_t x, int64_t y, int64_t w, int64_t h, int64_t r, int64_t color) {
    GpSolidFill *b = 0; GpPath *p = 0;
    if (!sys.g || w < 1 || h < 1) return;
    GdipCreateSolidFill((ARGB)color, &b);
    if (r > w / 2) r = w / 2;
    if (r > h / 2) r = h / 2;
    if (r < 1) GdipFillRectangle(sys.g, (GpBrush *)b, x, y, w, h);
    else {
        REAL d = r * 2;
        GdipCreatePath(FillModeAlternate, &p);
        GdipAddPathArc(p, x, y, d, d, 180, 90); GdipAddPathArc(p, x + w - d, y, d, d, 270, 90);
        GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0, 90); GdipAddPathArc(p, x, y + h - d, d, d, 90, 90);
        GdipClosePathFigure(p);
        GdipFillPath(sys.g, (GpBrush *)b, p);
        GdipDeletePath(p);
    }
    GdipDeleteBrush((GpBrush *)b);
}
static void sys_line(double a, double b, double c, double d, double w, int64_t color) {
    GpPen *p = 0;
    if (!sys.g || GdipCreatePen1((ARGB)color, w, UnitWorld, &p)) return;
    GdipSetPenStartCap(p, LineCapRound); GdipSetPenEndCap(p, LineCapRound);
    GdipDrawLine(sys.g, p, a, b, c, d);
    GdipDeletePen(p);
}
static void sys_clip(int64_t x, int64_t y, int64_t w, int64_t h) {
    if (!sys.g) return;
    if (w < 1) GdipResetClip(sys.g); else GdipSetClipRect(sys.g, x, y, w, h, CombineModeReplace);
}
/* Fonts are kept: a window only uses a few sizes. */
static GpFont *sys_font(int64_t size, bool bold) {
    static struct { int64_t size; bool bold; GpFont *f; } known[32];
    int i = 0;
    for (; i < 32 && known[i].f; i++) if (known[i].size == size && known[i].bold == bold) return known[i].f;
    GpFontFamily *fam = 0; GpFont *f = 0;
    if (GdipCreateFontFamilyFromName(bold ? L"Segoe UI Semibold" : L"Segoe UI", 0, &fam)) GdipGetGenericFontFamilySansSerif(&fam);
    GdipCreateFont(fam, size, 0, UnitWorld, &f);
    GdipDeleteFontFamily(fam);
    if (i < 32) { known[i].size = size; known[i].bold = bold; known[i].f = f; }
    return f;
}
/* Align: 0 left, 1 centre, 2 right. Text longer than one line wraps if `wrap`. */
static void sys_text(const Str *s, int64_t x, int64_t y, int64_t w, int64_t h, int64_t size, bool bold, int64_t align, bool wrap, int64_t color, int64_t *width) {
    if (!sys.g || !s->len) { if (width) *width = 0; return; }
    wchar_t *t = sys_wide(s);
    GpStringFormat *f = 0; GpSolidFill *b = 0;
    GdipStringFormatGetGenericTypographic(&f);
    GpStringFormat *g = 0; GdipCloneStringFormat(f, &g);
    GdipSetStringFormatFlags(g, (wrap ? 0 : StringFormatFlagsNoWrap) | StringFormatFlagsMeasureTrailingSpaces);
    GdipSetStringFormatAlign(g, align == 1 ? StringAlignmentCenter : align == 2 ? StringAlignmentFar : StringAlignmentNear);
    GdipSetStringFormatLineAlign(g, wrap ? StringAlignmentNear : StringAlignmentCenter);
    GdipSetStringFormatTrimming(g, StringTrimmingEllipsisCharacter);
    RectF r = { x, y, w, h }, o;
    GpFont *font = sys_font(size, bold);
    if (width) {
        r.Width = 100000;
        GdipSetStringFormatAlign(g, StringAlignmentNear);
        GdipMeasureString(sys.g, t, -1, font, &r, g, &o, 0, 0);
        *width = (int64_t)(o.Width + 0.5);
    } else {
        GdipCreateSolidFill((ARGB)color, &b);
        GdipDrawString(sys.g, t, -1, font, &r, g, (GpBrush *)b);
        GdipDeleteBrush((GpBrush *)b);
    }
    GdipDeleteStringFormat(g);
    free(t);
}
/* A decoded picture, or 0. */
/* Decoded by Windows, which also knows WebP. Shrunk to fit `most` if above 0. */
static int64_t sys_image(const Str *data, int64_t most) {
    static const GUID factory = { 0xcacaf262, 0x9370, 0x4615, { 0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a } };
    static const GUID ifactory = { 0xec5ec8a9, 0xc395, 0x4314, { 0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70 } };
    static const GUID pbgra = { 0x6fddc324, 0x4e03, 0x4bfe, { 0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x10 } };
    static IWICImagingFactory *f;
    if (!f) { CoInitializeEx(0, COINIT_APARTMENTTHREADED); if (CoCreateInstance(&factory, 0, CLSCTX_INPROC_SERVER, &ifactory, (void **)&f)) { f = 0; return 0; } }
    IWICStream *s = 0; IWICBitmapDecoder *d = 0; IWICBitmapFrameDecode *r = 0; IWICBitmapScaler *z = 0; IWICFormatConverter *c = 0;
    GpBitmap *b = 0; UINT w = 0, h = 0; uint8_t *px = 0;
    bool ok = data->len && !IWICImagingFactory_CreateStream(f, &s) && !IWICStream_InitializeFromMemory(s, data->ptr, (DWORD)data->len)
        && !IWICImagingFactory_CreateDecoderFromStream(f, (IStream *)s, 0, WICDecodeMetadataCacheOnDemand, &d) && !IWICBitmapDecoder_GetFrame(d, 0, &r)
        && !IWICBitmapFrameDecode_GetSize(r, &w, &h) && w && h && w <= 8192 && h <= 8192;
    IWICBitmapSource *src = (IWICBitmapSource *)r;
    if (ok && most > 0) {
        UINT m = (UINT)(most * (sys.scale > 0 ? sys.scale : 1)), big = w > h ? w : h;
        if (big > m) {
            w = w * m / big; h = h * m / big;
            if (!w) w = 1;
            if (!h) h = 1;
            ok = !IWICImagingFactory_CreateBitmapScaler(f, &z) && !IWICBitmapScaler_Initialize(z, src, w, h, WICBitmapInterpolationModeFant);
            src = (IWICBitmapSource *)z;
        }
    }
    ok = ok && !IWICImagingFactory_CreateFormatConverter(f, &c) && !IWICFormatConverter_Initialize(c, src, &pbgra, WICBitmapDitherTypeNone, 0, 0, WICBitmapPaletteTypeCustom);
    ok = ok && (px = malloc((size_t)w * h * 4)) && !IWICFormatConverter_CopyPixels(c, 0, w * 4, w * h * 4, px);
    ok = ok && !GdipCreateBitmapFromScan0(w, h, w * 4, PixelFormat32bppPARGB, px, &b); /* it keeps using px */
    if (c) IWICFormatConverter_Release(c);
    if (z) IWICBitmapScaler_Release(z);
    if (r) IWICBitmapFrameDecode_Release(r);
    if (d) IWICBitmapDecoder_Release(d);
    if (s) IWICStream_Release(s);
    if (!ok) { free(px); return 0; }
    return (int64_t)(intptr_t)b;
}
static GpPath *sys_round(double x, double y, double w, double h, double r) {
    GpPath *p = 0; REAL d = r * 2;
    GdipCreatePath(FillModeAlternate, &p);
    GdipAddPathArc(p, x, y, d, d, 180, 90); GdipAddPathArc(p, x + w - d, y, d, d, 270, 90);
    GdipAddPathArc(p, x + w - d, y + h - d, d, d, 0, 90); GdipAddPathArc(p, x, y + h - d, d, d, 90, 90);
    GdipClosePathFigure(p);
    return p;
}
/* A picture filling a square with round corners. */
static void sys_icon(int64_t p, int64_t x, int64_t y, int64_t size, int64_t r) {
    GpImage *i = (GpImage *)(intptr_t)p; GpTexture *t = 0; UINT w, h;
    if (!sys.g || !i || size < 1) return;
    GdipGetImageWidth(i, &w); GdipGetImageHeight(i, &h);
    if (GdipCreateTexture(i, WrapModeClamp, &t)) return;
    GdipTranslateTextureTransform(t, x, y, MatrixOrderPrepend);
    GdipScaleTextureTransform(t, (REAL)size / w, (REAL)size / h, MatrixOrderPrepend);
    GdipSetInterpolationMode(sys.g, InterpolationModeHighQualityBicubic);
    GpPath *q = sys_round(x, y, size, size, r < 1 ? 1 : r);
    GdipFillPath(sys.g, (GpBrush *)t, q);
    GdipDeletePath(q); GdipDeleteBrush((GpBrush *)t);
}
/* One colour at the top turning into another at the bottom. */
static void sys_fade(int64_t x, int64_t y, int64_t w, int64_t h, int64_t top, int64_t bottom) {
    GpLineGradient *b = 0; GpRect r = { x, y - 1, w, h + 2 };
    if (!sys.g || w < 1 || h < 1 || GdipCreateLineBrushFromRectI(&r, (ARGB)top, (ARGB)bottom, LinearGradientModeVertical, WrapModeTileFlipXY, &b)) return;
    GdipFillRectangle(sys.g, (GpBrush *)b, x, y, w, h);
    GdipDeleteBrush((GpBrush *)b);
}
static void sys_picture(int64_t p, int64_t x, int64_t y, int64_t w, int64_t h, int64_t sx, int64_t sy, int64_t sw, int64_t sh) {
    GpImage *i = (GpImage *)(intptr_t)p;
    if (!sys.g || !i) return;
    UINT a, b;
    GdipGetImageWidth(i, &a); GdipGetImageHeight(i, &b);
    /* Pixel art stays sharp when a part of it is enlarged. */
    GdipSetInterpolationMode(sys.g, sw ? InterpolationModeNearestNeighbor : InterpolationModeHighQualityBicubic);
    if (!sw) { sx = sy = 0; sw = a; sh = b; }
    GdipDrawImageRectRectI(sys.g, i, x, y, w, h, sx, sy, sw, sh, UnitPixel, 0, 0, 0);
}
static bool sys_copy(const Str *s) {
    wchar_t *t = sys_wide(s);
    size_t n = (wcslen(t) + 1) * sizeof *t;
    HGLOBAL g = GlobalAlloc(GMEM_MOVEABLE, n);
    bool ok = g && OpenClipboard(sys.w);
    if (ok) { memcpy(GlobalLock(g), t, n); GlobalUnlock(g); EmptyClipboard(); ok = SetClipboardData(CF_UNICODETEXT, g) != 0; CloseClipboard(); }
    if (!ok && g) GlobalFree(g);
    free(t);
    return ok;
}
static bool sys_paste(Str *out) {
    if (!OpenClipboard(sys.w)) return false;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    wchar_t *t = h ? GlobalLock(h) : 0;
    if (t) { sys_put_wide(out, t, wcslen(t)); GlobalUnlock(h); }
    CloseClipboard();
    return t != 0;
}
#else
#include <signal.h>
#include <sys/wait.h>
#include <fcntl.h>
#include <unistd.h>
#include <time.h>
/* Starts a program in `dir`, or here if that is "". `in` and `out` become its
   input and output, unless they are -1. */
static int64_t sys_spawn(char **v, const char *dir, int in, int out, int err) {
    int gone[2];
    if (pipe(gone)) return 0;
    fcntl(gone[1], F_SETFD, FD_CLOEXEC);
    fflush(stdout);
    pid_t p = fork();
    if (!p) {
        if (in >= 0) dup2(in, 0);
        if (out >= 0) dup2(out, 1);
        if (err >= 0) dup2(err, 2);
        if (*dir && chdir(dir)) _exit(127);
        execvp(v[0], v);
        (void)!write(gone[1], "x", 1);
        _exit(127);
    }
    close(gone[1]);
    char c;
    bool bad = p < 0 || read(gone[0], &c, 1) == 1;
    close(gone[0]);
    if (bad && p > 0) waitpid(p, 0, 0);
    return bad ? 0 : p;
}
static void sys_quoted(FILE *f, const char *name, const uint8_t *s, int64_t n) {
    fprintf(f, "%s = \"", name);
    for (int64_t i = 0; i < n; i++) {
        if (s[i] == '"' || s[i] == '\\') fputc('\\', f);
        if (s[i] == '\n') fputs("\\n", f);
        else if (s[i] == '\r') fputs("\\r", f);
        else fputc(s[i], f);
    }
    fputs("\"\n", f);
}
/* Runs curl. What to ask goes through its input, not its arguments, which every
   user of this computer can read. */
static int64_t sys_http(const Str *method, const Str *url, const Str *headers, const Str *body, Str *out) {
    bool local = url->len > 17 && !memcmp(url->ptr, "http://127.0.0.1:", 17);
    if (!local && (url->len < 8 || memcmp(url->ptr, "https://", 8))) return 0;
    if (memchr(url->ptr, 0, url->len) || (body->len && memchr(body->ptr, 0, body->len))) return 0;
    FILE *ask = tmpfile(), *got = tmpfile();
    if (!ask || !got) { if (ask) fclose(ask); if (got) fclose(got); return 0; }
    sys_quoted(ask, "request", method->ptr, method->len);
    sys_quoted(ask, "url", url->ptr, url->len);
    for (int64_t i = 0; i < headers->len;) {
        int64_t e = i;
        while (e < headers->len && headers->ptr[e] != '\r' && headers->ptr[e] != '\n') e++;
        if (e > i) sys_quoted(ask, "header", headers->ptr + i, e - i);
        i = e + 1;
    }
    if (body->len) sys_quoted(ask, "data-raw", body->ptr, body->len);
    fflush(ask); rewind(ask);
    char *v[] = { "curl", "-q", "-s", "-L", "--max-redirs", "10", "--proto-redir", "=https", "--connect-timeout", "30", "--globoff", "-w", "\n%{http_code}", "-K", "-", 0 };
    int64_t p = sys_spawn(v, "", fileno(ask), fileno(got), -1);
    int how = 1;
    if (p) waitpid(p, &how, 0);
    fclose(ask);
    int64_t status = 0;
    if (!how) {
        fseek(got, 0, SEEK_END);
        long n = ftell(got);
        char code[4] = {0};
        if (n >= 4 && !fseek(got, n - 3, SEEK_SET) && fread(code, 1, 3, got) == 3) status = atoi(code);
        rewind(got);
        char b[4096];
        for (n -= 4; status && n > 0;) {
            size_t k = fread(b, 1, n < 4096 ? n : 4096, got);
            if (!k) { status = 0; break; }
            str_put(out, b, k);
            n -= k;
        }
    }
    fclose(got);
    return status;
}
static bool sys_protect(const Str *in, Str *out, bool lock) { (void)in; (void)out; (void)lock; return false; }
static int64_t sys_start(const Str *a, int64_t n, const Str *dir, const Str *log) {
    char **v = calloc(n + 1, sizeof *v), *d = c_text(dir), *l = c_text(log);
    if (!v) vow_panic("allocator", "out of memory");
    for (int64_t i = 0; i < n; i++) v[i] = c_text(a + i);
    int f = log->len ? open(l, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, 0600) : -1;
    int64_t p = n && (f >= 0 || !log->len) ? sys_spawn(v, d, -1, f, f) : 0;
    if (f >= 0) close(f);
    for (int64_t i = 0; i < n; i++) free(v[i]);
    free(v); free(d); free(l);
    return p;
}
static int64_t sys_exit_code(int64_t p) {
    int how;
    pid_t r = p > 0 ? waitpid(p, &how, WNOHANG) : -1;
    if (!r) return -1;
    if (r < 0) return 1;
    return WIFEXITED(how) ? WEXITSTATUS(how) : 128 + WTERMSIG(how);
}
static bool sys_open(const Str *s) {
    char *t = c_text(s);
#ifdef __APPLE__
    char *v[] = { "open", t, 0 };
#else
    char *v[] = { "xdg-open", t, 0 };
#endif
    int64_t p = sys_spawn(v, "", -1, -1, -1);
    free(t);
    return p != 0;
}
static int64_t sys_none(void) { vow_panic("lib/window.vow", "windows only work on Windows for now"); }
#define sys_window(...) sys_none()
#define sys_poll(...) sys_none()
#define sys_frame(...) sys_none()
#define sys_show(...) sys_none()
#define sys_rect(...) sys_none()
#define sys_line(...) sys_none()
#define sys_clip(...) sys_none()
#define sys_text(...) sys_none()
#define sys_image(...) sys_none()
#define sys_icon(...) sys_none()
#define sys_fade(...) sys_none()
#define sys_picture(...) sys_none()
#define sys_copy(...) sys_none()
#define sys_paste(...) sys_none()
#endif
