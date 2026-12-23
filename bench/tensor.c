#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static void add_scaled(float *y, const float *x, float k, int64_t n) { for (int64_t i = 0; i < n; i++) y[i] += k * x[i]; }
static float dot(const float *x, const float *y, int64_t n) { float s = 0; for (int64_t i = 0; i < n; i++) s += x[i] * y[i]; return s; }
static float *make(int64_t n, int64_t k) { float *m = malloc(n * n * 4); for (int64_t i = 0; i < n * n; i++) m[i] = i * k % 17; return m; }
int main(void) {
    int64_t n = 768;
    float *a = make(n, 7), *b = make(n, 5), *c = calloc(n * n, 4), total = 0;
    for (int64_t i = 0; i < n; i++) for (int64_t k = 0; k < n; k++) add_scaled(c + i * n, b + k * n, a[i * n + k], n);
    for (int64_t i = 0; i < n; i++) for (int64_t k = 0; k < n; k++) total = total * 0.5f + dot(a + i * n, b + k * n, n);
    printf("%lld %lld\n", (long long)c[n * 9 + 5], (long long)total);
}
