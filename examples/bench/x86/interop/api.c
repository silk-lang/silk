#include "api.h"

extern unsigned hook(unsigned x);

unsigned c_leaf(unsigned x) {
    return (x ^ (x >> 13)) * 1664525u + 1013904223u;
}

unsigned c_loop(unsigned n) {
    unsigned x = 711u;
    for (unsigned i = 0; i < n; ++i) {
        x = hook(x);
    }
    return x;
}

unsigned c_sum(unsigned n) {
    unsigned sum = 0;
    for (unsigned i = 0; i < n; ++i) {
        sum += hook(i);
    }
    return sum;
}
