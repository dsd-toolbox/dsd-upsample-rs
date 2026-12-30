/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Leak loop for the C interface: every lifecycle path many times; run under
 * AddressSanitizer with detect_leaks=1 (tools/c-leak.sh). Usage: leak IN.dsf OUTDIR N */
#include "private_file.h" /* first: see there */
#include "dsd_upsample.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int32_t sink(void *u, const uint8_t *const *c, uint32_t n, size_t b) {
    (void)c; (void)n; (void)b;
    int *stop = u;
    return stop && *stop > 0 && --*stop == 0;
}

struct self { dsdup_stream *st; int freed; };
static int32_t free_self(void *u, const uint8_t *const *c, uint32_t n, size_t b) {
    (void)c; (void)n; (void)b;
    struct self *s = u;
    if (!s->freed) { dsdup_stream_free(s->st); s->freed = 1; }
    return 0;
}

/* Frees the stream and its own user data in the callback; a later call is a use after
 * free that ASan reports. */
struct owner { dsdup_stream *st; int armed; };
static int32_t free_owner(void *u, const uint8_t *const *c, uint32_t n, size_t b) {
    (void)c; (void)n; (void)b;
    struct owner *o = u;
    if (o->armed) { dsdup_stream_free(o->st); free(o); }
    return 0;
}

static int32_t cancel_at(void *u, uint64_t d, uint64_t t) {
    (void)d; (void)t;
    int *k = u;
    return --*k > 0;
}

/* Writes a mono 16-bit 44100 Hz WAV impulse response (a few taps); returns 0 on success. */
static int write_ir(const char *path) {
    static const int16_t taps[16] = {16000, 4000, 0, 0, 1000, 0, 0, 0, -500, 0, 0, 0, 0, 0, 0, 0};
    uint32_t data = (uint32_t)sizeof taps, rate = 44100, riff = 36 + data, brate = rate * 2;
    uint16_t pcm = 1, ch = 1, align = 2, bits = 16;
    uint32_t fmtlen = 16;
    FILE *f = create_private(path);
    if (!f) return 1;
    fwrite("RIFF", 1, 4, f); fwrite(&riff, 4, 1, f); fwrite("WAVEfmt ", 1, 8, f);
    fwrite(&fmtlen, 4, 1, f); fwrite(&pcm, 2, 1, f); fwrite(&ch, 2, 1, f);
    fwrite(&rate, 4, 1, f); fwrite(&brate, 4, 1, f); fwrite(&align, 2, 1, f);
    fwrite(&bits, 2, 1, f); fwrite("data", 1, 4, f); fwrite(&data, 4, 1, f);
    fwrite(taps, 1, sizeof taps, f);
    return fclose(f) != 0;
}

int main(int argc, char **argv) {
    if (argc != 4) { fprintf(stderr, "usage: leak IN.dsf OUTDIR N\n"); return 2; }
    int n = atoi(argv[3]);
    char out[4096];
    snprintf(out, sizeof out, "%s/leak.dsf", argv[2]);
    static uint8_t l[200000], r[200000];
    for (size_t i = 0; i < sizeof l; i++) { l[i] = (uint8_t)(0x69 ^ (i * 31)); r[i] = 0x69; }
    const uint8_t *two[2] = {l, r};
    static double pcm[44100];
    for (size_t i = 0; i < 44100; i++) pcm[i] = 0.2 * (double)((int)(i % 200) - 100) / 100.0;
    const double *one[1] = {pcm};
    char irpath[4096];
    snprintf(irpath, sizeof irpath, "%s/ir.wav", argv[2]);
    if (write_ir(irpath)) { fprintf(stderr, "cannot write %s\n", irpath); return 1; }
    static const double itaps[16] = {1.0, 0.25, 0, 0, 0.0625, 0, 0, 0, -0.03, 0, 0, 0, 0, 0, 0, 0};
    for (int i = 0; i < n; i++) {
        dsdup_settings s;
        dsdup_settings_init(&s, i % 2 ? DSDUP_OUT_DSD128 : DSDUP_OUT_DSD256);
        s.threads = i % 3 != 0;
        /* whole file; cancelled every third time; errors: bad paths and settings */
        int k = 2;
        dsdup_report rep;
        dsdup_convert_file(argv[1], out, &s, i % 3 == 0 ? cancel_at : NULL, &k, &rep);
        dsdup_convert_file("/nonexistent.dsf", out, &s, NULL, NULL, NULL);
        dsdup_settings bad = s; bad.order = 99;
        dsdup_convert_file(argv[1], out, &bad, NULL, NULL, NULL);
        (void)dsdup_last_error();
        /* streams: finished; stopped by the callback; freed without finish; freed in callback */
        dsdup_stream *st = NULL;
        if (dsdup_stream_new(&s, DSDUP_IN_DSD, 2822400, 2, sink, NULL, &st) == DSDUP_OK) {
            dsdup_stream_push_dsd(st, two, sizeof l);
            uint64_t o; dsdup_stream_finish(st, &o);
            dsdup_counters c; dsdup_stream_counters(st, 0, &c);
            uint64_t d; dsdup_stream_delay(st, &d);
            dsdup_stream_free(st);
        }
        int stop = 1;
        if (dsdup_stream_new(&s, DSDUP_IN_DSD, 2822400, 2, sink, &stop, &st) == DSDUP_OK) {
            dsdup_stream_push_dsd(st, two, sizeof l);
            dsdup_stream_free(st);
        }
        if (dsdup_stream_new(&s, DSDUP_IN_PCM, 44100, 1, sink, NULL, &st) == DSDUP_OK) {
            dsdup_stream_push_pcm(st, one, 44100);
            dsdup_stream_free(st); /* no finish */
        }
        struct self me = {0};
        if (dsdup_stream_new(&s, DSDUP_IN_DSD, 2822400, 2, free_self, &me, &me.st) == DSDUP_OK) {
            dsdup_stream_push_dsd(me.st, two, sizeof l); /* frees itself in the callback */
            if (!me.freed) dsdup_stream_free(me.st);
        }
        /* stream and user data freed in the callback during finish */
        struct owner *ow = malloc(sizeof *ow);
        if (!ow) return 1;
        ow->armed = 0;
        if (dsdup_stream_new(&s, DSDUP_IN_DSD, 2822400, 2, free_owner, ow, &ow->st) == DSDUP_OK) {
            dsdup_stream_push_dsd(ow->st, two, 64);
            dsdup_stream *fin = ow->st;
            ow->armed = 1;
            uint64_t o;
            if (dsdup_stream_finish(fin, &o) != DSDUP_OK) return 1;
        } else {
            free(ow);
        }
        /* room filter: from a file and from taps; conversion and stream with it; the
         * stream keeps its own reference after the handle is freed; error paths */
        {
            const char *paths[2] = {irpath, irpath};
            dsdup_room *rm = NULL, *rt = NULL, *bad = NULL;
            if (dsdup_room_load(paths, 1, &rm) == DSDUP_OK) {
                double g;
                dsdup_room_peak_gain_db(rm, &g);
                dsdup_report rr;
                dsdup_convert_file_room(argv[1], out, &s, rm, NULL, NULL, &rr);
                dsdup_convert_file_room(argv[1], out, &s, rm, i % 2 ? cancel_at : NULL, &k, NULL);
                dsdup_room_free(rm);
            }
            dsdup_room_load(paths, 2, &bad); /* one file per channel */
            dsdup_room_free(bad);
            bad = NULL;
            const char *missing[1] = {"/nonexistent.wav"};
            dsdup_room_load(missing, 1, &bad);
            dsdup_room_load(paths, 0, &bad);
            dsdup_room_load(NULL, 1, &bad);
            if (dsdup_room_from_taps(44100, 1, 16, itaps, &rt) == DSDUP_OK) {
                dsdup_stream *rs = NULL;
                if (dsdup_stream_new_room(&s, rt, DSDUP_IN_PCM, 44100, 1, sink, NULL, &rs) == DSDUP_OK) {
                    dsdup_room_free(rt); /* before push and finish */
                    rt = NULL;
                    dsdup_stream_push_pcm(rs, one, 44100);
                    uint64_t o; dsdup_stream_finish(rs, &o);
                    dsdup_stream_free(rs);
                }
                dsdup_room_free(rt);
            }
            dsdup_room_from_taps(44100, 7, 16, itaps, &bad);
            dsdup_room_from_taps(48000, 1, 16, itaps, &bad);
            dsdup_room_from_taps(44100, 1, 0, itaps, &bad);
            dsdup_room_from_taps(44100, 1, 16, NULL, &bad);
        }
        dsdup_stream_new(&s, 9, 2822400, 2, sink, NULL, &st); /* error path */
    }
    printf("leak loop: %d iterations done\n", n);
    return 0;
}
