/* SPDX-License-Identifier: MIT OR Apache-2.0
 * The plain CRFB loop of modulator.rs with its arithmetic in REAL (float, double or long
 * double), for the word-length table of tools/modulator/research.py. The input stays double, so
 * only the loop differs. Not part of the library. Build with -ffp-contract=off. */
#include <stddef.h>

void prec_run(int n, const double *a0, const double *g0, const double *b0, const double *c0,
              const double *in, unsigned char *bits, size_t len)
{
    REAL a[8], g[4], b[9], c[8], x[8] = {0};
    int odd = n % 2;
    for (int i = 0; i < n; i++) { a[i] = (REAL)a0[i]; c[i] = (REAL)c0[i]; }
    for (int i = 0; i < n / 2; i++) g[i] = (REAL)g0[i];
    for (int i = 0; i <= n; i++) b[i] = (REAL)b0[i];
    for (size_t t = 0; t < len; t++) {
        REAL u = (REAL)in[t];
        int bit = c[n - 1] * x[n - 1] + b[n] * u >= 0;
        REAL v = bit ? 1 : -1;
        for (int k = n / 2 - 1; k >= 0; k--) {
            int p = odd + 2 * k, q = p + 1;
            REAL w = b[p] * u - g[k] * x[q];
            REAL s = (p > 0 ? x[p] + c[p - 1] * x[p - 1] : x[p]) + w;
            s = s - a[p] * v;
            x[q] = (x[q] + (b[q] * u - a[q] * v)) + c[p] * s;
            x[p] = s;
        }
        if (odd) x[0] = (x[0] + b[0] * u) - a[0] * v;
        bits[t] = (unsigned char)bit;
    }
}
