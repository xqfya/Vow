#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <stdbool.h>
int main(void) {
    int64_t n = 50000000, count = 0;
    bool *prime = malloc(n + 1);
    memset(prime, 1, n + 1);
    for (int64_t i = 2; i * i <= n; i++)
        if (prime[i]) for (int64_t j = i * i; j <= n; j += i) prime[j] = false;
    for (int64_t k = 2; k <= n; k++) if (prime[k]) count++;
    printf("%lld\n", (long long)count);
    free(prime);
}
