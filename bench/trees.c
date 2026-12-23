#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
typedef struct Tree { int tag; struct Tree *l, *r; } Tree;
static Tree build(int64_t d) {
    Tree t = {0};
    if (d == 0) return t;
    t.tag = 1;
    t.l = malloc(sizeof(Tree)); *t.l = build(d - 1);
    t.r = malloc(sizeof(Tree)); *t.r = build(d - 1);
    return t;
}
static int64_t count(const Tree *t) { return t->tag ? 1 + count(t->l) + count(t->r) : 1; }
static void drop(Tree *t) { if (t->tag) { drop(t->l); free(t->l); drop(t->r); free(t->r); } }
int main(void) {
    int64_t total = 0;
    for (int i = 0; i < 40; i++) { Tree t = build(16); total += count(&t); drop(&t); }
    printf("%lld\n", (long long)total);
}
