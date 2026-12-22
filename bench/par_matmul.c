#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <omp.h>
static double *make(int64_t n, double k) {
    double *m = malloc(n * n * sizeof *m);
    for (int64_t i = 0; i < n; i++) for (int64_t j = 0; j < n; j++) m[i * n + j] = k * (double)(i - j) * (double)(i + j);
    return m;
}
int main(void) {
    int64_t n = 1200;
    double *a = make(n, 0.5), *b = make(n, 0.25), *c = calloc(n * n, sizeof *c);
    double start = omp_get_wtime();
    #pragma omp parallel for schedule(dynamic, 8)
    for (int64_t i = 0; i < n; i++) for (int64_t k = 0; k < n; k++) {
        double x = a[i * n + k];
        for (int64_t j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j];
    }
    printf("%lld %lld\n", (long long)c[n * n / 2 + n / 2], (long long)((omp_get_wtime() - start) * 1e9));
}
