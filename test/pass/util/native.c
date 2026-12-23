/* The library that util/native.vow loads. */
#include <stdint.h>
#ifdef _WIN32
#define OUT __declspec(dllexport)
#else
#define OUT
#endif
typedef struct { int32_t x, y; } Small;
typedef struct { double x, y, z; } Big;
typedef struct { float r; } Single;
typedef struct { uint8_t a, b, c; } Odd;
OUT int32_t add(int32_t a, int32_t b) { return a + b; }
OUT Small flip(Small s) { Small r = {s.y, s.x}; return r; }
OUT Big scale(Big b, double k) { Big r = {b.x * k, b.y * k, b.z * k}; b.x = 0; return r; }
OUT Single halve(Single s) { s.r /= 2; return s; }
OUT Odd next(Odd o) { o.a++; o.b++; o.c++; return o; }
OUT uint8_t is_even(int32_t x) { return x % 2 == 0; }
OUT int64_t many(int8_t a, uint16_t b, float c, double d, int64_t e, Small f, Big g) { return a + b + (int64_t)c + (int64_t)d + e + f.x + f.y + (int64_t)g.z; }
OUT int64_t each(int64_t n, Small (*f)(Small, void *), void *data) {
    int64_t t = 0;
    for (int64_t i = 0; i < n; i++) { Small s = {(int32_t)i, 1}, r = f(s, data); t += r.x * r.y; }
    return t;
}
OUT int32_t answer = 42;
