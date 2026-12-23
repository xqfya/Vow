#include <stdio.h>
#include <stdint.h>
#include <omp.h>
static int64_t escape(double cr, double ci) {
    double x = 0, y = 0;
    int64_t n = 0;
    while (n < 1000 && x * x + y * y <= 4.0) {
        double t = x * x - y * y + cr;
        y = 2.0 * x * y + ci;
        x = t;
        n++;
    }
    return n;
}
int main(void) {
    int64_t size = 1000, total = 0;
    double start = omp_get_wtime();
    #pragma omp parallel for schedule(dynamic, 8) reduction(+ : total)
    for (int64_t y = 0; y < size; y++)
        for (int64_t x = 0; x < size; x++) total += escape(3.0 * (double)x / (double)size - 2.0, 2.0 * (double)y / (double)size - 1.0);
    printf("%lld %lld\n", (long long)total, (long long)((omp_get_wtime() - start) * 1e9));
}
