/* The host conformance plugin of the Hybrid plugin ABI: a plugin library that calls every
 * function of every interface the host offers and checks the rules no type expresses.
 *
 * Build it next to hybrid.h and cases.h (generated from the ABI definition):
 *     cc -std=c11 -shared -fPIC -pthread -I<include> -DHYBRID_TARGET='"<target triple>"' \
 *         -o libhybrid_host_conformance.so conformance.c
 * and load it as a plugin. HYBRID_TARGET is the host's target triple (hosts that check it).
 *
 * Every function runs in several modes: valid-looking arguments (`plain`; a real world, block,
 * item and key where the host has them), edge values (`edge`: empty, zero, maxima, NaN,
 * optional records left out), invalid UTF-8 (`bad-utf8`), a world handle and an item stack
 * the host never handed out (`stale-world`, `stale-stack`: never OK), a string buffer of
 * capacity 0 (`small-buf`: BUFFER_TOO_SMALL with the needed length), `[global]` functions from
 * foreign threads (`thread`: never refused as wrong owner or phase), context functions with the
 * context of an earlier callback (`stale-ctx`: WRONG_PHASE) and in a task of the global owner
 * on a world's subject (`wrong-owner`: WRONG_OWNER). List and byte sinks call the same function
 * again while they receive (re-entry). After every call: the status is one of the ABI and not
 * PANICKED, `last_error` answers NOT_FOUND after a success and a message after a failure,
 * nothing is written past a buffer or result record, user data the host refused is never
 * dropped, other user data at most once and never used after its drop.
 *
 * The host declares what it does not offer: an interface it does not hand out, a table of an
 * older minor, or UNSUPPORTED from a function. The report lists each such function; a function
 * that is not offered and not named in the declaration file fails the run, so does a declared
 * one that answers. Every slot of a table the host hands out must be filled.
 *
 * Environment: HYBRID_CONFORMANCE_OUT the report file (else conformance-report.txt in the
 * data folder of `hybrid.lifecycle`, else standard error); HYBRID_CONFORMANCE_DECLARED
 * the declaration: files (separated like PATH) with the functions the host does not offer, one
 * `interface.function` per line (`interface.*` for a whole interface, `#` starts a comment), and
 * `!threads` when the host does not take `[global]` calls from other threads while a callback of
 * the plugin runs (the thread cases are then skipped and the report says so).
 *
 * The report has one line per finding and per function, then a summary; its last line is
 * `verdict: pass` or `verdict: FAIL (...)`. */
/* SPDX-License-Identifier: Apache-2.0 */
#if !defined(_WIN32) && !defined(_POSIX_C_SOURCE)
#define _POSIX_C_SOURCE 200809L
#endif
#include <math.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#if defined(_WIN32)
#include <windows.h>
#define CONF_EXPORT __declspec(dllexport)
#else
#include <pthread.h>
#include <time.h>
#define CONF_EXPORT __attribute__((visibility("default")))
#endif

#include "hybrid.h"

#if defined(__GNUC__)
#define CONF_MAYBE_UNUSED __attribute__((unused))
#else
#define CONF_MAYBE_UNUSED
#endif

#ifndef HYBRID_TARGET
#define HYBRID_TARGET "native"
#endif

/* ---- Declarations the generated cases use ---- */

#define CONF_CANARY 16
#define CONF_BUF 64
#define CONF_THREADS 4
#define CONF_TOKENS 8192
#define CONF_ARENA 32

enum { CONF_TIER_CORE, CONF_TIER_COMMON, CONF_TIER_EXTENSION };
enum { CONF_OWNER_GLOBAL, CONF_OWNER_HOST, CONF_OWNER_READ, CONF_OWNER_WRITE };
enum { CONF_OUT_VALUE, CONF_OUT_SIZED, CONF_OUT_STACK };
enum {
    CONF_F_CTX = 1,
    CONF_F_STR_IN = 2,
    CONF_F_WORLD_IN = 4,
    CONF_F_STACK_IN = 8,
    CONF_F_STR_OUT = 16,
    CONF_F_LIST_OUT = 32,
    CONF_F_BYTES_OUT = 64,
    CONF_F_SUBJECT_WORLD = 128
};
enum {
    CONF_PLAIN,
    CONF_EDGE,
    CONF_BAD_UTF8,
    CONF_STALE_WORLD,
    CONF_STALE_STACK,
    CONF_SMALL_BUF,
    CONF_THREAD,
    CONF_STALE_CTX,
    CONF_WRONG_OWNER,
    CONF_NESTED,
    CONF_MODES
};
static const char *const conf_mode_names[CONF_MODES] = {
    "plain", "edge", "bad-utf8", "stale-world", "stale-stack", "small-buf", "thread", "stale-ctx", "wrong-owner", "nested",
};
static const char *const conf_tier_names[] = {"core", "common", "extension"};

typedef struct ConfCall ConfCall;
typedef HybridStatus (*ConfCaseFn)(ConfCall *c, const void *table);

typedef struct {
    const char *name;
    uint16_t major;
    uint16_t minor;
    size_t size;
    int tier;
} ConfInterface;

typedef struct {
    int iface;
    const char *name;
    size_t offset;
    int tier;
    int owner;
    unsigned flags;
    ConfCaseFn call;
} ConfFunction;

struct ConfCall {
    int fn;
    const void *table;
    int mode;
    int depth;
    const char *phase;
    HybridContext *ctx;
    HybridPluginId plugin;
    void *arena[CONF_ARENA];
    int arena_len;
    int tokens[8];
    int token_len;
    HybridItemStack stacks[8];
    int stack_len;
    int out_kind;
    void *out;
    size_t out_size;
    const uint8_t *canary;
    HybridStrBuf *buf;
    size_t buf_cap;
    HybridByteSink sink;
    long pushes;
    int null_push;
    int nested;
};

/* The host and what the plugin found out about it. */
static const HybridHostRoot *root;
static HybridPluginId self;
static const void *conf_tables[64];
static uint16_t conf_minors[64];
static HybridWorldHandle conf_world_handle;
static int conf_have_world;
static HybridKey conf_stone;
static HybridBlockState conf_stone_state;
static HybridContext *conf_stale_ctx;
static const HybridItems *conf_items_table;
static const uint8_t conf_empty[1];
static const uint8_t conf_bad_utf8[] = {0xff, 0xfe, 0xc3, 0x28};
static struct {
    uint32_t size;
    uint16_t major;
    uint16_t minor;
} conf_service_table = {8, 1, 0};

/* ---- Report ---- */

static FILE *conf_report;
static atomic_flag conf_lock = ATOMIC_FLAG_INIT;
static atomic_int conf_violation_count;
static int conf_verdict_written;
static int conf_violations_at_verdict;

static void conf_locked(int on) {
    if (on) {
        while (atomic_flag_test_and_set_explicit(&conf_lock, memory_order_acquire)) {
        }
    } else {
        atomic_flag_clear_explicit(&conf_lock, memory_order_release);
    }
}

static void conf_line(const char *fmt, ...) {
    va_list args;
    conf_locked(1);
    FILE *out = conf_report ? conf_report : stderr;
    va_start(args, fmt);
    vfprintf(out, fmt, args);
    va_end(args);
    fputc('\n', out);
    fflush(out);
    conf_locked(0);
}

static HybridStr conf_s(const char *s) {
    HybridStr out = {(const uint8_t *)s, strlen(s)};
    return out;
}

static void conf_log(const char *message) {
    if (root != NULL) {
        root->log(self, HYBRID_LOG_LEVEL_INFO, conf_s(message));
    }
}

/* Results per function. */
typedef struct {
    atomic_int calls;
    atomic_int answered; /* a status other than UNSUPPORTED */
    atomic_int unsupported;
    atomic_int violations;
    int absent;
    int null_slot;
    int plain_status;
    size_t plain_len;
} ConfResult;


/* The helpers the generated cases call. */
static void conf_callback(void *user, const char *type);
static void conf_pushed(void *state, const void *item);
static void conf_drop(void *user);
static void *conf_user(ConfCall *c);
static void *conf_alloc(ConfCall *c, size_t size);
static HybridPluginId conf_plugin(ConfCall *c);
static HybridContext *conf_ctx(ConfCall *c);
static const void *conf_pointer(ConfCall *c);
static size_t conf_count(ConfCall *c, size_t n);
CONF_MAYBE_UNUSED static void *conf_opt(ConfCall *c, void *p);
static uint64_t conf_uint(ConfCall *c, size_t size);
static int64_t conf_int(ConfCall *c, size_t size);
static double conf_float(ConfCall *c);
static HybridBool conf_bool(ConfCall *c);
static HybridUuid conf_uuid(ConfCall *c);
static HybridWorldHandle conf_world(ConfCall *c);
static HybridKey conf_key(ConfCall *c);
static HybridBlockState conf_state(ConfCall *c);
static HybridItemStack conf_stack(ConfCall *c);
static HybridStr conf_str(ConfCall *c);
static HybridText conf_text(ConfCall *c);
static HybridBytes conf_bytes(ConfCall *c);
static HybridBlockPos conf_pos(ConfCall *c);
static HybridVec3 conf_vec3(ConfCall *c);
static HybridStrBuf *conf_strbuf(ConfCall *c);
static const HybridByteSink *conf_bytesink(ConfCall *c);
static void conf_out(ConfCall *c, void *out, size_t size, uint8_t *canary, int kind);
static HybridStatus conf_done(ConfCall *c, HybridStatus status);

#include "cases.h"

static ConfResult conf_results[CONF_FUNCTIONS];

static const char *conf_iface_name(int fn) { return fn < 0 ? "-" : conf_interfaces[conf_functions[fn].iface].name; }
static const char *conf_fn_name(int fn) { return fn < 0 ? "-" : conf_functions[fn].name; }

static void conf_violation(int fn, const char *phase, int mode, const char *fmt, ...) {
    char message[512];
    va_list args;
    va_start(args, fmt);
    vsnprintf(message, sizeof message, fmt, args);
    va_end(args);
    atomic_fetch_add(&conf_violation_count, 1);
    if (fn >= 0) {
        atomic_fetch_add(&conf_results[fn].violations, 1);
    }
    conf_line("FAIL %s %s %s.%s: %s", phase ? phase : "-", mode >= 0 ? conf_mode_names[mode] : "-", conf_iface_name(fn),
              conf_fn_name(fn), message);
}

/* ---- Threads ---- */

static void conf_sleep_ms(int ms) {
#if defined(_WIN32)
    Sleep((DWORD)ms);
#else
    struct timespec t = {ms / 1000, (long)(ms % 1000) * 1000000L};
    nanosleep(&t, NULL);
#endif
}

typedef void (*ConfThreadFn)(int index);
static ConfThreadFn conf_thread_body;
static atomic_int conf_threads_done;

static void conf_pool_body(int index) {
    conf_thread_body(index);
    atomic_fetch_add(&conf_threads_done, 1);
}

typedef struct {
    void (*body)(int);
    int arg;
} ConfStart;

#if defined(_WIN32)
static DWORD WINAPI conf_thread_main(LPVOID p) {
    ConfStart start = *(ConfStart *)p;
    free(p);
    start.body(start.arg);
    return 0;
}
#else
static void *conf_thread_main(void *p) {
    ConfStart start = *(ConfStart *)p;
    free(p);
    start.body(start.arg);
    return NULL;
}
#endif

static int conf_start_thread(void (*body)(int), int arg) {
    ConfStart *start = (ConfStart *)malloc(sizeof *start);
    if (start == NULL) {
        return 0;
    }
    start->body = body;
    start->arg = arg;
#if defined(_WIN32)
    HANDLE h = CreateThread(NULL, 0, conf_thread_main, start, 0, NULL);
    if (h != NULL) {
        CloseHandle(h);
        return 1;
    }
#else
    pthread_t t;
    if (pthread_create(&t, NULL, conf_thread_main, start) == 0) {
        pthread_detach(t);
        return 1;
    }
#endif
    free(start);
    return 0;
}

static int64_t conf_now_ms(void) {
#if defined(_WIN32)
    return (int64_t)GetTickCount64();
#else
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
#endif
}

/* Starts a detached thread running `body(arg)`; 0 when it could not. */
static int conf_start_thread(void (*body)(int), int arg);

/* Runs `body` on CONF_THREADS new threads and waits up to `seconds` for them; 0 when they did
 * not all finish in time (they are left running). */
static int conf_run_threads(ConfThreadFn body, int seconds) {
    conf_thread_body = body;
    atomic_store(&conf_threads_done, 0);
    int started = 0;
    for (int i = 0; i < CONF_THREADS; i++) {
        started += conf_start_thread(conf_pool_body, i);
    }
    for (int waited = 0; atomic_load(&conf_threads_done) < started; waited += 10) {
        if (waited >= seconds * 1000) {
            return 0;
        }
        conf_sleep_ms(10);
    }
    return started == CONF_THREADS ? 1 : -1;
}

/* ---- User data: every pointer the plugin hands over with a drop function is a token ---- */

enum { CONF_TOKEN_HANDED = 1, CONF_TOKEN_ACCEPTED, CONF_TOKEN_REFUSED };
typedef struct {
    atomic_int state;
    atomic_int drops;
    int fn;
    int mode;
    const char *phase;
} ConfToken;
static ConfToken conf_tokens[CONF_TOKENS];
static atomic_int conf_token_next;

static int conf_token_of(const void *user) {
    const char *p = (const char *)user;
    const char *base = (const char *)conf_tokens;
    if (p < base || p >= base + sizeof conf_tokens || (size_t)(p - base) % sizeof(ConfToken) != 0) {
        return -1;
    }
    return (int)((size_t)(p - base) / sizeof(ConfToken));
}

static void conf_drop(void *user) {
    int t = conf_token_of(user);
    if (t < 0) {
        conf_violation(-1, "drop", -1, "the host called a drop function with a pointer the plugin never handed over");
        return;
    }
    ConfToken *k = &conf_tokens[t];
    int drops = atomic_fetch_add(&k->drops, 1) + 1;
    if (drops > 1) {
        conf_violation(k->fn, k->phase, k->mode, "the host dropped the same user data %d times", drops);
    } else if (atomic_load(&k->state) == CONF_TOKEN_REFUSED) {
        conf_violation(k->fn, k->phase, k->mode, "the host dropped the user data of a refused call (the caller keeps it)");
    }
}

static void conf_callback(void *user, const char *type) {
    if (user == NULL) {
        return;
    }
    int t = conf_token_of(user);
    if (t < 0) {
        conf_violation(-1, "callback", -1, "%s got a user pointer the plugin never handed over", type);
    } else if (atomic_load(&conf_tokens[t].drops) > 0) {
        conf_violation(conf_tokens[t].fn, conf_tokens[t].phase, conf_tokens[t].mode, "%s ran after its user data was dropped", type);
    } else if (atomic_load(&conf_tokens[t].state) == CONF_TOKEN_REFUSED) {
        conf_violation(conf_tokens[t].fn, conf_tokens[t].phase, conf_tokens[t].mode, "%s ran for a refused call", type);
    }
}

static void *conf_user(ConfCall *c) {
    int t = atomic_fetch_add(&conf_token_next, 1);
    if (t >= CONF_TOKENS || c->token_len >= (int)(sizeof c->tokens / sizeof c->tokens[0])) {
        return NULL;
    }
    ConfToken *k = &conf_tokens[t];
    k->fn = c->fn;
    k->mode = c->mode;
    k->phase = c->phase;
    atomic_store(&k->state, CONF_TOKEN_HANDED);
    c->tokens[c->token_len++] = t;
    return k;
}

/* ---- Argument helpers ---- */

static void *conf_alloc(ConfCall *c, size_t size) {
    void *p = calloc(1, size + CONF_CANARY);
    if (p == NULL || c->arena_len >= CONF_ARENA) {
        free(p);
        fprintf(stderr, "conformance: out of memory\n");
        abort();
    }
    c->arena[c->arena_len++] = p;
    return p;
}

static int conf_mode(const ConfCall *c) { return c->mode == CONF_NESTED || c->mode == CONF_THREAD ? CONF_PLAIN : c->mode; }

static HybridPluginId conf_plugin(ConfCall *c) { return c->plugin; }
static HybridContext *conf_ctx(ConfCall *c) { return c->ctx; }
static const void *conf_pointer(ConfCall *c) {
    (void)c;
    return &conf_service_table;
}
static size_t conf_count(ConfCall *c, size_t n) { return conf_mode(c) == CONF_EDGE ? 0 : n; }
CONF_MAYBE_UNUSED static void *conf_opt(ConfCall *c, void *p) { return conf_mode(c) == CONF_EDGE ? NULL : p; }

static uint64_t conf_uint(ConfCall *c, size_t size) {
    if (conf_mode(c) != CONF_EDGE) {
        return 1;
    }
    return size >= 8 ? UINT64_MAX : (UINT64_C(1) << (size * 8)) - 1;
}

static int64_t conf_int(ConfCall *c, size_t size) {
    if (conf_mode(c) != CONF_EDGE) {
        return 1;
    }
    return size >= 8 ? INT64_MIN : -(INT64_C(1) << (size * 8 - 1));
}

static double conf_float(ConfCall *c) { return conf_mode(c) == CONF_EDGE ? NAN : 1.0; }
static HybridBool conf_bool(ConfCall *c) { return conf_mode(c) == CONF_EDGE ? 2 : 1; }

static HybridUuid conf_uuid(ConfCall *c) {
    HybridUuid u = {0, 0};
    if (conf_mode(c) != CONF_EDGE) {
        u.hi = UINT64_C(0x5eed5eed5eed4eed);
        u.lo = UINT64_C(0xa5eed5eed5eed5ee);
    }
    return u;
}

static HybridWorldHandle conf_world(ConfCall *c) {
    HybridWorldHandle stale = {0x7ffffff0u, 0xdeadbeefu};
    int m = conf_mode(c);
    if (m == CONF_STALE_WORLD || m == CONF_EDGE || !conf_have_world) {
        return stale;
    }
    return conf_world_handle;
}

static HybridKey conf_key(ConfCall *c) { return conf_mode(c) == CONF_EDGE ? HYBRID_KEY_NONE : (conf_stone ? conf_stone : 1); }
static HybridBlockState conf_state(ConfCall *c) {
    return conf_mode(c) == CONF_EDGE ? HYBRID_BLOCK_STATE_NONE : (conf_stone_state != HYBRID_BLOCK_STATE_NONE ? conf_stone_state : 1);
}

static HybridItemStack conf_stack(ConfCall *c) {
    int m = conf_mode(c);
    if (m == CONF_STALE_STACK) {
        return UINT64_C(0x5eed5eed5eed5eed);
    }
    if (m == CONF_EDGE || conf_items_table == NULL || conf_stone == 0 || c->stack_len >= 8) {
        return HYBRID_ITEM_STACK_EMPTY;
    }
    HybridItemStack s = HYBRID_ITEM_STACK_EMPTY;
    if (conf_items_table->create(self, conf_stone, 1, &s) != HYBRID_STATUS_OK) {
        return HYBRID_ITEM_STACK_EMPTY;
    }
    c->stacks[c->stack_len++] = s;
    return s;
}

static HybridStr conf_str(ConfCall *c) {
    switch (conf_mode(c)) {
    case CONF_EDGE: {
        HybridStr s = {conf_empty, 0};
        return s;
    }
    case CONF_BAD_UTF8: {
        HybridStr s = {conf_bad_utf8, sizeof conf_bad_utf8};
        return s;
    }
    default:
        return conf_s("conformance");
    }
}

static HybridText conf_text(ConfCall *c) {
    HybridText t = {conf_str(c), conf_mode(c) == CONF_EDGE ? HYBRID_TEXT_FORMAT_JSON : HYBRID_TEXT_FORMAT_PLAIN};
    return t;
}

static HybridBytes conf_bytes(ConfCall *c) {
    HybridBytes b = {conf_empty, 0};
    if (conf_mode(c) != CONF_EDGE) {
        b.ptr = (const uint8_t *)"conformance";
        b.len = 11;
    }
    return b;
}

static HybridBlockPos conf_pos(ConfCall *c) {
    HybridBlockPos p = {0, 64, 0};
    if (conf_mode(c) == CONF_EDGE) {
        p.x = INT32_MAX;
        p.y = INT32_MIN;
        p.z = INT32_MAX;
    }
    return p;
}

static HybridVec3 conf_vec3(ConfCall *c) {
    HybridVec3 v = {0.5, 64.0, 0.5};
    if (conf_mode(c) == CONF_EDGE) {
        v.x = NAN;
        v.y = INFINITY;
        v.z = -INFINITY;
    }
    return v;
}

/* ---- Outputs ---- */

static HybridStrBuf *conf_strbuf(ConfCall *c) {
    HybridStrBuf *b = (HybridStrBuf *)conf_alloc(c, sizeof *b);
    size_t cap = conf_mode(c) == CONF_SMALL_BUF ? 0 : c->buf_cap;
    uint8_t *mem = (uint8_t *)conf_alloc(c, cap);
    memset(mem, 0xa5, cap + CONF_CANARY);
    b->ptr = mem;
    b->cap = cap;
    b->len = 0;
    c->buf = b;
    return b;
}

static void conf_nested_call(ConfCall *c);

static void conf_sink_write(void *state, HybridBytes data) {
    ConfCall *c = (ConfCall *)state;
    c->pushes++;
    if (data.len > 0 && data.ptr == NULL) {
        c->null_push = 1;
    }
    conf_nested_call(c);
}

static const HybridByteSink *conf_bytesink(ConfCall *c) {
    c->sink.size = (uint32_t)sizeof c->sink;
    c->sink.state = c;
    c->sink.write = conf_sink_write;
    return &c->sink;
}

static void conf_pushed(void *state, const void *item) {
    ConfCall *c = (ConfCall *)state;
    c->pushes++;
    if (item == NULL) {
        c->null_push = 1;
    }
    conf_nested_call(c);
}

static void conf_out(ConfCall *c, void *out, size_t size, uint8_t *canary, int kind) {
    memset(out, 0, size);
    memset(canary, 0xa5, CONF_CANARY);
    if (kind == CONF_OUT_SIZED) {
        uint32_t s = (uint32_t)size;
        memcpy(out, &s, sizeof s);
    }
    c->out_kind = kind;
    c->out = out;
    c->out_size = size;
    c->canary = canary;
}

static int conf_canary_ok(const uint8_t *p) {
    for (int i = 0; i < CONF_CANARY; i++) {
        if (p[i] != 0xa5) {
            return 0;
        }
    }
    return 1;
}

static void conf_release(HybridItemStack s) {
    if (conf_items_table != NULL && s != HYBRID_ITEM_STACK_EMPTY) {
        conf_items_table->release(self, s);
    }
}

/* Checks a finished call: status, outputs, `last_error`, user data; then frees its arguments. */
static HybridStatus conf_done(ConfCall *c, HybridStatus status) {
    int fn = c->fn;
    if (status < HYBRID_STATUS_OK || status > HYBRID_STATUS_DENIED) {
        conf_violation(fn, c->phase, c->mode, "answered %d, not a status of the ABI", (int)status);
    } else if (status == HYBRID_STATUS_PANICKED) {
        conf_violation(fn, c->phase, c->mode, "the host panicked (PANICKED)");
    }
    if (c->canary != NULL && !conf_canary_ok(c->canary)) {
        conf_violation(fn, c->phase, c->mode, "wrote past its %zu-byte result", c->out_size);
    }
    if (c->buf != NULL) {
        if (!conf_canary_ok(c->buf->ptr + c->buf->cap)) {
            conf_violation(fn, c->phase, c->mode, "wrote past the capacity %zu of the string buffer", c->buf->cap);
        }
        if (status == HYBRID_STATUS_OK && c->buf->len > c->buf->cap) {
            conf_violation(fn, c->phase, c->mode, "answered OK with len %zu above the capacity %zu", c->buf->len, c->buf->cap);
        }
        if (status == HYBRID_STATUS_BUFFER_TOO_SMALL && c->buf->len <= c->buf->cap) {
            conf_violation(fn, c->phase, c->mode, "answered BUFFER_TOO_SMALL with len %zu, not above the capacity %zu",
                           c->buf->len, c->buf->cap);
        }
    } else if (status == HYBRID_STATUS_BUFFER_TOO_SMALL) {
        conf_violation(fn, c->phase, c->mode, "answered BUFFER_TOO_SMALL without a string buffer");
    }
    if (c->null_push) {
        conf_violation(fn, c->phase, c->mode, "handed a null element or null bytes to a sink");
    }
    if (status >= HYBRID_STATUS_OK && status <= HYBRID_STATUS_DENIED) {
        char message[512];
        HybridStrBuf e = {(uint8_t *)message, sizeof message, 0};
        HybridStatus s = root->last_error(&e);
        if (status == HYBRID_STATUS_OK && s != HYBRID_STATUS_NOT_FOUND) {
            conf_violation(fn, c->phase, c->mode, "last_error answers %d after a successful call (NOT_FOUND expected)", (int)s);
        } else if (status != HYBRID_STATUS_OK && !((s == HYBRID_STATUS_OK && e.len > 0) || s == HYBRID_STATUS_BUFFER_TOO_SMALL)) {
            conf_violation(fn, c->phase, c->mode, "answered %d but last_error has no message (it answers %d, len %zu)", (int)status,
                           (int)s, e.len);
        }
    }
    for (int i = 0; i < c->token_len; i++) {
        ConfToken *k = &conf_tokens[c->tokens[i]];
        if (status == HYBRID_STATUS_OK) {
            atomic_store(&k->state, CONF_TOKEN_ACCEPTED);
        } else {
            atomic_store(&k->state, CONF_TOKEN_REFUSED);
            if (atomic_load(&k->drops) > 0) {
                conf_violation(fn, c->phase, c->mode, "refused the call (%d) but dropped its user data", (int)status);
            }
        }
    }
    if (c->out_kind == CONF_OUT_STACK && status == HYBRID_STATUS_OK) {
        HybridItemStack s;
        memcpy(&s, c->out, sizeof s);
        conf_release(s);
    }
    for (int i = 0; i < c->stack_len; i++) {
        conf_release(c->stacks[i]);
    }
    for (int i = 0; i < c->arena_len; i++) {
        free(c->arena[i]);
    }
    c->arena_len = 0;
    return status;
}

/* ---- Running cases ---- */

static int conf_present(int fn) {
    const ConfFunction *f = &conf_functions[fn];
    const uint32_t *table = (const uint32_t *)conf_tables[f->iface];
    return table != NULL && f->offset + sizeof(void (*)(void)) <= table[0];
}

static int conf_slot_filled(int fn) {
    const ConfFunction *f = &conf_functions[fn];
    void (*slot)(void);
    memcpy(&slot, (const char *)conf_tables[f->iface] + f->offset, sizeof slot);
    return slot != NULL;
}

static void conf_init_call(ConfCall *c, int fn, int mode, const char *phase, HybridContext *ctx) {
    memset(c, 0, sizeof *c);
    c->fn = fn;
    c->table = conf_tables[conf_functions[fn].iface];
    c->mode = mode;
    c->phase = phase;
    c->ctx = ctx;
    c->plugin = self;
    c->buf_cap = CONF_BUF;
}

/* A sink's first element calls the same function again (once, in plain calls). */
static void conf_nested_call(ConfCall *c) {
    if (c->depth > 0 || c->nested || (c->mode != CONF_PLAIN && c->mode != CONF_THREAD)) {
        return;
    }
    c->nested = 1;
    ConfCall n;
    conf_init_call(&n, c->fn, CONF_NESTED, c->phase, c->ctx);
    n.depth = 1;
    conf_functions[c->fn].call(&n, n.table);
}

/* The watchdog: a call of the hooks' thread that does not return within CONF_HANG_SECONDS
 * fails the run (the report ends with a verdict, so a runner can stop the host). */
#define CONF_HANG_SECONDS 30
static atomic_int conf_watch_fn = -1;
static atomic_int conf_watch_mode;
static atomic_llong conf_watch_since;
static const char *_Atomic conf_watch_phase;

static void conf_watch(int fn, int mode, const char *phase) {
    atomic_store(&conf_watch_mode, mode);
    atomic_store(&conf_watch_phase, phase);
    atomic_store(&conf_watch_since, (long long)conf_now_ms());
    atomic_store(&conf_watch_fn, fn);
}

static void conf_watchdog(int unused) {
    (void)unused;
    for (;;) {
        conf_sleep_ms(1000);
        int fn = atomic_load(&conf_watch_fn);
        if (fn >= 0 && conf_now_ms() - atomic_load(&conf_watch_since) > CONF_HANG_SECONDS * 1000) {
            conf_violation(fn, atomic_load(&conf_watch_phase), atomic_load(&conf_watch_mode),
                           "did not return within %d s (a deadlock: a lock held while the plugin's sink or callback ran?)",
                           CONF_HANG_SECONDS);
            conf_line("verdict: FAIL (a call does not return)");
            return;
        }
    }
}

static HybridStatus conf_run(int fn, int mode, const char *phase, HybridContext *ctx) {
    ConfResult *r = &conf_results[fn];
    if (!conf_present(fn) || r->null_slot) {
        return -1;
    }
    ConfCall c;
    conf_init_call(&c, fn, mode, phase, ctx);
    if (mode != CONF_THREAD) {
        conf_watch(fn, mode, phase);
    }
    HybridStatus s = conf_functions[fn].call(&c, c.table);
    size_t len = c.buf != NULL ? c.buf->len : 0;
    if (mode == CONF_PLAIN && s == HYBRID_STATUS_BUFFER_TOO_SMALL && c.buf != NULL) {
        /* The needed length must fit. */
        ConfCall again;
        conf_init_call(&again, fn, mode, phase, ctx);
        again.buf_cap = len;
        s = conf_functions[fn].call(&again, again.table);
        if (s == HYBRID_STATUS_BUFFER_TOO_SMALL && again.buf != NULL && again.buf->len <= len) {
            conf_violation(fn, phase, mode, "answered BUFFER_TOO_SMALL again for a buffer of the needed length %zu", len);
        }
        len = again.buf != NULL ? again.buf->len : 0;
    }
    atomic_fetch_add(&r->calls, 1);
    if (s == HYBRID_STATUS_UNSUPPORTED) {
        atomic_fetch_add(&r->unsupported, 1);
    } else {
        atomic_fetch_add(&r->answered, 1);
    }
    switch (mode) {
    case CONF_PLAIN:
        r->plain_status = s;
        r->plain_len = s == HYBRID_STATUS_OK ? len : 0;
        break;
    case CONF_STALE_WORLD:
        if (s == HYBRID_STATUS_OK) {
            conf_violation(fn, phase, mode, "accepted a world handle it never handed out");
        }
        break;
    case CONF_STALE_STACK:
        if (s == HYBRID_STATUS_OK) {
            conf_violation(fn, phase, mode, "accepted an item stack handle it never handed out");
        }
        break;
    case CONF_SMALL_BUF:
        if (r->plain_status == HYBRID_STATUS_OK && r->plain_len > 0 && s != HYBRID_STATUS_BUFFER_TOO_SMALL) {
            conf_violation(fn, phase, mode, "answered %d for a buffer of capacity 0 (BUFFER_TOO_SMALL expected)", (int)s);
        }
        break;
    case CONF_STALE_CTX:
        if (s != HYBRID_STATUS_WRONG_PHASE && s != HYBRID_STATUS_UNSUPPORTED) {
            conf_violation(fn, phase, mode, "answered %d for the context of an earlier callback (WRONG_PHASE expected)", (int)s);
        }
        break;
    case CONF_WRONG_OWNER:
        if (s != HYBRID_STATUS_WRONG_OWNER && s != HYBRID_STATUS_UNSUPPORTED) {
            conf_violation(fn, phase, mode, "answered %d in a task of the global owner (WRONG_OWNER expected)", (int)s);
        }
        break;
    case CONF_THREAD:
        if ((s == HYBRID_STATUS_WRONG_OWNER || s == HYBRID_STATUS_WRONG_PHASE) && s != r->plain_status) {
            conf_violation(fn, phase, mode, "refused a call from another thread with %d ([global] functions take any thread)",
                           (int)s);
        }
        break;
    default:
        break;
    }
    if (mode != CONF_THREAD) {
        conf_watch(-1, mode, phase);
    }
    conf_line("call %s %s %s.%s %d", phase, conf_mode_names[mode], conf_iface_name(fn), conf_fn_name(fn), (int)s);
    return s;
}

static int conf_first_is_ctx(int fn) { return (conf_functions[fn].flags & CONF_F_CTX) != 0; }

/* Every function of the plugin's own id (not context functions) in the modes that apply. */
static void conf_run_plugin_functions(const char *phase) {
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (conf_first_is_ctx(fn)) {
            continue;
        }
        unsigned flags = conf_functions[fn].flags;
        conf_run(fn, CONF_PLAIN, phase, NULL);
        conf_run(fn, CONF_EDGE, phase, NULL);
        if (flags & CONF_F_STR_IN) {
            conf_run(fn, CONF_BAD_UTF8, phase, NULL);
        }
        if (flags & CONF_F_WORLD_IN) {
            conf_run(fn, CONF_STALE_WORLD, phase, NULL);
        }
        if (flags & CONF_F_STACK_IN) {
            conf_run(fn, CONF_STALE_STACK, phase, NULL);
        }
        if (flags & CONF_F_STR_OUT) {
            conf_run(fn, CONF_SMALL_BUF, phase, NULL);
        }
    }
}

/* Every context function with the context `ctx` that owns what it may own. */
static void conf_run_ctx_functions(const char *phase, HybridContext *ctx) {
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (!conf_first_is_ctx(fn)) {
            continue;
        }
        unsigned flags = conf_functions[fn].flags;
        conf_run(fn, CONF_PLAIN, phase, ctx);
        conf_run(fn, CONF_EDGE, phase, ctx);
        if (flags & CONF_F_STR_IN) {
            conf_run(fn, CONF_BAD_UTF8, phase, ctx);
        }
        if (flags & CONF_F_WORLD_IN) {
            conf_run(fn, CONF_STALE_WORLD, phase, ctx);
        }
        if (flags & CONF_F_STACK_IN) {
            conf_run(fn, CONF_STALE_STACK, phase, ctx);
        }
        if (flags & CONF_F_STR_OUT) {
            conf_run(fn, CONF_SMALL_BUF, phase, ctx);
        }
    }
}

static void conf_run_stale_ctx(const char *phase) {
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (conf_first_is_ctx(fn)) {
            conf_run(fn, CONF_STALE_CTX, phase, conf_stale_ctx);
        }
    }
}

static void conf_thread_calls(int index) {
    for (int fn = index; fn < CONF_FUNCTIONS; fn += CONF_THREADS) {
        if (conf_functions[fn].owner == CONF_OWNER_GLOBAL && !conf_first_is_ctx(fn)) {
            conf_run(fn, CONF_THREAD, "enable", NULL);
        }
    }
}

/* ---- Interfaces and the root table ---- */

static int conf_find(const char *name) {
    for (int i = 0; i < CONF_INTERFACES; i++) {
        if (strcmp(conf_interfaces[i].name, name) == 0) {
            return i;
        }
    }
    return -1;
}

static int conf_fn(const char *iface, const char *name) {
    int i = conf_find(iface);
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (conf_functions[fn].iface == i && strcmp(conf_functions[fn].name, name) == 0) {
            return fn;
        }
    }
    return -1;
}

static const void *conf_table(const char *iface) {
    int i = conf_find(iface);
    return i < 0 ? NULL : conf_tables[i];
}

/* Usable when the table has the function and its slot is filled. */
static int conf_usable(const char *iface, const char *name) {
    int fn = conf_fn(iface, name);
    return fn >= 0 && conf_present(fn) && conf_slot_filled(fn);
}

static void conf_check_root(void) {
    if (root->size < sizeof(HybridHostRoot)) {
        conf_violation(-1, "load", -1, "the root table has size %u, below %zu", root->size, sizeof(HybridHostRoot));
    }
    if (root->abi_major != 1) {
        conf_violation(-1, "load", -1, "the root table has abi_major %u, not 1", root->abi_major);
    }
    uint16_t minor = 0xffff;
    if (root->interface(self, conf_s("hybrid.conformance.none"), 1, 0, &minor) != NULL) {
        conf_violation(-1, "load", -1, "interface hands out a table for an unknown name");
    }
    HybridStr bad = {conf_bad_utf8, sizeof conf_bad_utf8};
    if (root->interface(self, bad, 1, 0, NULL) != NULL) {
        conf_violation(-1, "load", -1, "interface hands out a table for a name of invalid UTF-8");
    }
    for (int i = 0; i < CONF_INTERFACES; i++) {
        const ConfInterface *f = &conf_interfaces[i];
        minor = 0xffff;
        const uint32_t *t = (const uint32_t *)root->interface(self, conf_s(f->name), f->major, 0, &minor);
        conf_tables[i] = t;
        if (t == NULL) {
            conf_line("interface %s %u: not offered", f->name, f->major);
            continue;
        }
        uint16_t major, table_minor;
        memcpy(&major, (const char *)t + 4, sizeof major);
        memcpy(&table_minor, (const char *)t + 6, sizeof table_minor);
        conf_minors[i] = table_minor;
        conf_line("interface %s %u.%u: offered, %u bytes", f->name, major, table_minor, t[0]);
        if (major != f->major || table_minor != minor || t[0] < 8) {
            conf_violation(-1, "load", -1, "%s: the table says %u.%u (%u bytes), interface said minor %u", f->name, major,
                           table_minor, t[0], minor);
        }
        if (root->interface(self, conf_s(f->name), (uint16_t)(f->major + 1), 0, NULL) != NULL) {
            conf_violation(-1, "load", -1, "%s: interface hands out a table for major %u", f->name, f->major + 1);
        }
        if (root->interface(self, conf_s(f->name), f->major, (uint16_t)(table_minor + 1), NULL) != NULL) {
            conf_violation(-1, "load", -1, "%s: interface hands out a table for minor %u above the offered %u", f->name,
                           table_minor + 1, table_minor);
        }
        if (root->interface(self, conf_s(f->name), f->major, 0, NULL) != t) {
            conf_violation(-1, "load", -1, "%s: interface hands out another table without minor_out", f->name);
        }
    }
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (conf_tables[conf_functions[fn].iface] == NULL || !conf_present(fn)) {
            conf_results[fn].absent = 1;
        } else if (!conf_slot_filled(fn)) {
            conf_results[fn].null_slot = 1;
            conf_violation(fn, "load", -1, "the table's slot is null (a host fills every slot; UNSUPPORTED for what it lacks)");
        }
    }
    root->log(self, HYBRID_LOG_LEVEL_DEBUG, conf_s(""));
    root->log(self, HYBRID_LOG_LEVEL_TRACE, bad);
    root->log(self, 99, conf_s("conformance: a message of an unknown log level"));
}

/* `last_error` with a buffer too small for the message of a failed call. */
static void conf_check_last_error(void) {
    int fn = conf_fn("hybrid.lifecycle", "find_service");
    if (fn < 0 || !conf_usable("hybrid.lifecycle", "find_service")) {
        conf_line("note: last_error with a small buffer not checked (no lifecycle.find_service)");
        return;
    }
    const HybridLifecycle *life = (const HybridLifecycle *)conf_table("hybrid.lifecycle");
    HybridServiceInfo info;
    memset(&info, 0, sizeof info);
    info.size = sizeof info;
    HybridStatus s = life->find_service(self, conf_s("hybrid.conformance.none"), &info);
    if (s == HYBRID_STATUS_OK || s == HYBRID_STATUS_UNSUPPORTED) {
        return;
    }
    uint8_t small[2 + CONF_CANARY];
    memset(small, 0xa5, sizeof small);
    HybridStrBuf e = {small, 2, 0};
    HybridStatus r = root->last_error(&e);
    if (r == HYBRID_STATUS_OK && e.len <= 2) {
        return; /* a message of up to two bytes fits */
    }
    if (r != HYBRID_STATUS_BUFFER_TOO_SMALL || e.len <= 2 || !conf_canary_ok(small + 2)) {
        conf_violation(-1, "load", -1, "last_error with a 2-byte buffer answers %d, len %zu (BUFFER_TOO_SMALL with the needed length expected)",
                       (int)r, e.len);
    }
}

/* What the plugin needs from the host for valid arguments: a world, a block, an item. */
static void conf_discover(void) {
    conf_items_table = conf_usable("hybrid.items", "create") ? (const HybridItems *)conf_table("hybrid.items") : NULL;
    if (conf_usable("hybrid.data", "key")) {
        const HybridData *data = (const HybridData *)conf_table("hybrid.data");
        if (data->key(self, conf_s("minecraft:stone"), &conf_stone) != HYBRID_STATUS_OK) {
            conf_stone = 0;
        }
    }
    conf_stone_state = HYBRID_BLOCK_STATE_NONE;
    if (conf_usable("hybrid.blocks", "parse_state")) {
        const HybridBlocks *blocks = (const HybridBlocks *)conf_table("hybrid.blocks");
        if (blocks->parse_state(self, conf_s("minecraft:stone"), &conf_stone_state) != HYBRID_STATUS_OK) {
            conf_stone_state = HYBRID_BLOCK_STATE_NONE;
        }
    }
}

static void conf_first_world(void *state, const HybridWorldHandle *world) {
    (void)state;
    if (!conf_have_world && world != NULL) {
        conf_world_handle = *world;
        conf_have_world = 1;
    }
}

static void conf_discover_world(void) {
    if (!conf_usable("hybrid.worlds", "list")) {
        return;
    }
    const HybridWorlds *worlds = (const HybridWorlds *)conf_table("hybrid.worlds");
    HybridListSink_WorldHandle sink = {(uint32_t)sizeof sink, NULL, conf_first_world};
    worlds->list(self, &sink);
}

/* ---- Ownership scenarios ---- */

/* User data of registrations the plugin removed: each dropped exactly once by `disable`. */
static int conf_removed[4];
static int conf_removed_len;

static void conf_removed_token(int token) {
    if (conf_removed_len < (int)(sizeof conf_removed / sizeof conf_removed[0])) {
        conf_removed[conf_removed_len++] = token;
    }
}

static HybridStatus conf_event_never(void *user, HybridContext *ctx, HybridEventHeader *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "EventFn");
    return HYBRID_STATUS_OK;
}

/* A handler added and removed again from a callback of the plugin. */
static void conf_unsubscribe_scenario(void) {
    if (!conf_usable("hybrid.events", "subscribe") || !conf_usable("hybrid.events", "unsubscribe")) {
        return;
    }
    const HybridEvents *events = (const HybridEvents *)conf_table("hybrid.events");
    ConfCall c;
    conf_init_call(&c, conf_fn("hybrid.events", "unsubscribe"), CONF_PLAIN, "enable", NULL);
    HybridSubscribeSpec spec;
    memset(&spec, 0, sizeof spec);
    spec.size = sizeof spec;
    spec.kind = HYBRID_EVENT_PLAYER_CHAT;
    spec.run = conf_event_never;
    spec.drop = conf_drop;
    spec.user = conf_user(&c);
    uint64_t handler = 0;
    HybridStatus s = events->subscribe(self, &spec, &handler);
    if (s != HYBRID_STATUS_OK) {
        atomic_store(&conf_tokens[c.tokens[0]].state, CONF_TOKEN_REFUSED);
        conf_line("scenario unsubscribe: subscribe while enabled answered %d", (int)s);
        return;
    }
    atomic_store(&conf_tokens[c.tokens[0]].state, CONF_TOKEN_ACCEPTED);
    s = events->unsubscribe(self, handler);
    if (s != HYBRID_STATUS_OK) {
        conf_violation(c.fn, "enable", -1, "removing a handler the plugin added answered %d", (int)s);
        return;
    }
    conf_removed_token(c.tokens[0]);
    conf_line("scenario unsubscribe: ok");
}

/* Batched physics events (events 1.29): BLOCK_PHYSICS takes the BATCH flag, the batch record kind
 * is no kind of its own, and a batch that arrives is well formed. */
static atomic_int conf_physics_singles, conf_physics_batches, conf_physics_bad;

static HybridStatus conf_physics_event(void *user, HybridContext *ctx, HybridEventHeader *event) {
    (void)ctx;
    conf_callback(user, "EventFn");
    if (event->kind == HYBRID_EVENT_BLOCK_PHYSICS) {
        atomic_fetch_add(&conf_physics_singles, 1);
    } else if (event->kind == HYBRID_EVENT_BLOCK_PHYSICS_BATCH && event->size >= sizeof(HybridPhysicsBatchEvent)) {
        const HybridPhysicsBatchEvent *b = (const HybridPhysicsBatchEvent *)event;
        atomic_fetch_add(&conf_physics_batches, 1);
        if (event->cancelled != 0 || b->entries.len < 2 || b->entries.len > 6 || b->entries.ptr == NULL) {
            atomic_fetch_add(&conf_physics_bad, 1);
        } else {
            for (size_t i = 0; i < b->entries.len; i++) {
                if (b->entries.ptr[i].cancelled != 0) {
                    atomic_fetch_add(&conf_physics_bad, 1);
                }
            }
        }
    } else {
        atomic_fetch_add(&conf_physics_bad, 1);
    }
    return HYBRID_STATUS_OK;
}

static void conf_physics_batch_scenario(void) {
    int events_index = conf_find("hybrid.events");
    if (events_index < 0 || conf_minors[events_index] < 29 || !conf_usable("hybrid.events", "subscribe")) {
        return;
    }
    const HybridEvents *events = (const HybridEvents *)conf_table("hybrid.events");
    ConfCall c;
    conf_init_call(&c, conf_fn("hybrid.events", "subscribe"), CONF_PLAIN, "enable", NULL);
    HybridSubscribeSpec spec;
    memset(&spec, 0, sizeof spec);
    spec.size = sizeof spec;
    spec.kind = HYBRID_EVENT_BLOCK_PHYSICS_BATCH;
    spec.run = conf_event_never;
    uint64_t handler = 0;
    HybridStatus s = events->subscribe(self, &spec, &handler);
    if (s == HYBRID_STATUS_OK) {
        conf_violation(c.fn, "enable", -1, "subscribing to the batch record kind BLOCK_PHYSICS_BATCH was accepted");
    }
    spec.kind = HYBRID_EVENT_BLOCK_PHYSICS;
    spec.flags = HYBRID_SUBSCRIBE_FLAG_BATCH;
    spec.run = conf_physics_event;
    spec.drop = conf_drop;
    spec.user = conf_user(&c);
    s = events->subscribe(self, &spec, &handler);
    atomic_store(&conf_tokens[c.tokens[0]].state, s == HYBRID_STATUS_OK ? CONF_TOKEN_ACCEPTED : CONF_TOKEN_REFUSED);
    if (s != HYBRID_STATUS_OK && s != HYBRID_STATUS_UNSUPPORTED) {
        conf_violation(c.fn, "enable", -1, "subscribing to BLOCK_PHYSICS with the BATCH flag answered %d", (int)s);
    }
    conf_line("scenario physics batch: subscribe %d", (int)s);
}

static void conf_physics_batch_summary(void) {
    conf_line("scenario physics batch: %d single events, %d batches", atomic_load(&conf_physics_singles),
              atomic_load(&conf_physics_batches));
    if (atomic_load(&conf_physics_bad) > 0) {
        conf_violation(conf_fn("hybrid.events", "subscribe"), "disable", -1,
                       "%d BLOCK_PHYSICS records were malformed (batch: cancelled header, count outside 2..6, no entries "
                       "or an entry not coming in uncancelled)",
                       atomic_load(&conf_physics_bad));
    }
}

/* ---- Locks: the host runs no plugin code under a lock of its own ---- */

/* Functions a plugin calls back from any callback. A host that runs the callback while it holds
 * a lock these take (its plugin list, its services) deadlocks on the same thread; the watchdog
 * fails the run. Debug builds of a host may also check every call into a plugin against the
 * locks the thread holds. */
static const char *const conf_reentry[][2] = {
    {"hybrid.lifecycle", "plugins"},
    {"hybrid.lifecycle", "find_service"},
    {"hybrid.lifecycle", "data_dir"},
};

static void conf_reenter(const char *phase) {
    int ran = 0;
    for (size_t i = 0; i < sizeof conf_reentry / sizeof conf_reentry[0]; i++) {
        if (conf_usable(conf_reentry[i][0], conf_reentry[i][1])) {
            conf_run(conf_fn(conf_reentry[i][0], conf_reentry[i][1]), CONF_PLAIN, phase, NULL);
            ran++;
        }
    }
    conf_line("scenario re-entry in %s: %d calls returned", phase, ran);
}

/* The structure hook: a `STRUCTURE_GENERATE` handler adds a transformer; both call back into the
 * host (once each), as plugins do while a generation thread places a structure. */
static atomic_int conf_structure_events, conf_structure_blocks;
static atomic_int conf_transformers_added, conf_transformers_dropped;
static int conf_transformer_user;

static void conf_transformer_drop(void *user) {
    if (user != &conf_transformer_user) {
        conf_violation(conf_fn("hybrid.worldgen", "transform"), "structure", -1, "dropped a transformer with foreign user data");
    }
    atomic_fetch_add(&conf_transformers_dropped, 1);
}

static HybridStatus conf_transform_block(void *user, HybridBlockPos pos, HybridBlockState current, HybridBlockState world,
                                       HybridBlockState *out) {
    (void)user;
    (void)pos;
    (void)world;
    if (atomic_fetch_add(&conf_structure_blocks, 1) == 0) {
        conf_reenter("structure-transform");
    }
    *out = current;
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_transform_entity(void *user, HybridStr data, const HybridTextOut *data_out, HybridBool *keep) {
    (void)user;
    (void)data;
    (void)data_out;
    *keep = 1;
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_structure_event(void *user, HybridContext *ctx, HybridEventHeader *event) {
    (void)ctx;
    (void)event;
    conf_callback(user, "EventFn");
    if (atomic_fetch_add(&conf_structure_events, 1) == 0) {
        conf_reenter("structure-generate");
    }
    const HybridWorldgen *worldgen = (const HybridWorldgen *)conf_table("hybrid.worldgen");
    HybridStructureTransformer spec;
    memset(&spec, 0, sizeof spec);
    spec.size = sizeof spec;
    spec.user = &conf_transformer_user;
    spec.block = conf_transform_block;
    spec.entity = conf_transform_entity;
    spec.drop = conf_transformer_drop;
    HybridStatus s = worldgen->transform(self, &spec);
    if (s == HYBRID_STATUS_OK) {
        atomic_fetch_add(&conf_transformers_added, 1);
    } else {
        conf_violation(conf_fn("hybrid.worldgen", "transform"), "structure", -1,
                       "adding a transformer from a STRUCTURE_GENERATE handler answered %d", (int)s);
    }
    return HYBRID_STATUS_OK;
}

static void conf_structure_scenario(void) {
    if (!conf_usable("hybrid.events", "subscribe") || !conf_usable("hybrid.worldgen", "transform")) {
        return;
    }
    const HybridEvents *events = (const HybridEvents *)conf_table("hybrid.events");
    ConfCall c;
    conf_init_call(&c, conf_fn("hybrid.events", "subscribe"), CONF_PLAIN, "enable", NULL);
    HybridSubscribeSpec spec;
    memset(&spec, 0, sizeof spec);
    spec.size = sizeof spec;
    spec.kind = HYBRID_EVENT_STRUCTURE_GENERATE;
    spec.run = conf_structure_event;
    spec.drop = conf_drop;
    spec.user = conf_user(&c);
    uint64_t handler = 0;
    HybridStatus s = events->subscribe(self, &spec, &handler);
    atomic_store(&conf_tokens[c.tokens[0]].state, s == HYBRID_STATUS_OK ? CONF_TOKEN_ACCEPTED : CONF_TOKEN_REFUSED);
    conf_line("scenario structures: subscribe %d", (int)s);
}

static void conf_structure_summary(void) {
    int added = atomic_load(&conf_transformers_added);
    int dropped = atomic_load(&conf_transformers_dropped);
    conf_line("scenario structures: %d events, %d transformed blocks, %d transformers added, %d dropped",
              atomic_load(&conf_structure_events), atomic_load(&conf_structure_blocks), added, dropped);
    if (dropped > added) {
        conf_violation(conf_fn("hybrid.worldgen", "transform"), "disable", -1, "dropped %d transformers, %d were added", dropped,
                       added);
    }
}

static void conf_scenarios(void) {
    if (conf_items_table != NULL && conf_stone != 0) {
        HybridItemStack s = HYBRID_ITEM_STACK_EMPTY;
        if (conf_items_table->create(self, conf_stone, 1, &s) == HYBRID_STATUS_OK) {
            HybridStatus first = conf_items_table->release(self, s);
            HybridStatus second = conf_items_table->release(self, s);
            HybridKey kind = 0;
            HybridStatus after = conf_items_table->kind(self, s, &kind);
            int fn = conf_fn("hybrid.items", "release");
            if (first != HYBRID_STATUS_OK) {
                conf_violation(fn, "enable", -1, "releasing a stack the plugin created answered %d", (int)first);
            }
            if (second == HYBRID_STATUS_OK) {
                conf_violation(fn, "enable", -1, "released the same stack twice (a released handle is stale)");
            }
            if (after == HYBRID_STATUS_OK) {
                conf_violation(conf_fn("hybrid.items", "kind"), "enable", -1, "answered for a released stack");
            }
            conf_line("scenario items: release %d, second release %d, kind after release %d", (int)first, (int)second, (int)after);
        }
    }
    if (conf_usable("hybrid.lifecycle", "provide_service") && conf_usable("hybrid.lifecycle", "find_service") &&
        conf_usable("hybrid.lifecycle", "withdraw_service")) {
        const HybridLifecycle *life = (const HybridLifecycle *)conf_table("hybrid.lifecycle");
        HybridStr name = conf_s("hybrid.conformance.service");
        HybridStatus provided = life->provide_service(self, name, 7, &conf_service_table);
        HybridServiceInfo info;
        memset(&info, 0, sizeof info);
        info.size = sizeof info;
        HybridStatus found = life->find_service(self, name, &info);
        HybridStatus withdrawn = life->withdraw_service(self, name);
        HybridServiceInfo gone;
        memset(&gone, 0, sizeof gone);
        gone.size = sizeof gone;
        HybridStatus after = life->find_service(self, name, &gone);
        if (provided == HYBRID_STATUS_OK &&
            (found != HYBRID_STATUS_OK || info.table != (const void *)&conf_service_table || info.version != 7)) {
            conf_violation(conf_fn("hybrid.lifecycle", "find_service"), "enable", -1,
                           "does not find the service the plugin offered (%d, version %u)", (int)found, info.version);
        }
        if (provided == HYBRID_STATUS_OK && withdrawn == HYBRID_STATUS_OK && after != HYBRID_STATUS_NOT_FOUND) {
            conf_violation(conf_fn("hybrid.lifecycle", "find_service"), "enable", -1,
                           "answers %d for a withdrawn service (NOT_FOUND expected)", (int)after);
        }
        conf_line("scenario services: provide %d, find %d, withdraw %d, find after %d", (int)provided, (int)found,
                  (int)withdrawn, (int)after);
    }
}

/* ---- Tasks: owner and stale-context cases ---- */

static atomic_int conf_tasks_pending;
static int conf_task_global_ran, conf_task_world_ran;

static void conf_tasks_finished(void) {
    if (atomic_fetch_sub(&conf_tasks_pending, 1) == 1) {
        conf_line("tasks finished");
        conf_log("conformance: tasks finished");
    }
}

static HybridStatus conf_task_global(void *user, HybridContext *ctx) {
    (void)user;
    if (conf_task_global_ran++) {
        return HYBRID_STATUS_OK;
    }
    if (conf_have_world) {
        for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
            if (conf_first_is_ctx(fn) && (conf_functions[fn].flags & CONF_F_SUBJECT_WORLD)) {
                conf_run(fn, CONF_WRONG_OWNER, "task-global", ctx);
            }
        }
    } else {
        conf_line("note: wrong-owner cases not run: the host lists no world");
    }
    if (conf_stale_ctx != NULL) {
        conf_run_stale_ctx("task-global");
    }
    conf_tasks_finished();
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_task_world(void *user, HybridContext *ctx) {
    (void)user;
    if (conf_task_world_ran++) {
        return HYBRID_STATUS_OK;
    }
    conf_run_ctx_functions("task-world", ctx);
    conf_tasks_finished();
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_task_never(void *user, HybridContext *ctx) {
    (void)ctx;
    conf_callback(user, "TaskFn");
    conf_violation(conf_fn("hybrid.scheduler", "cancel"), "task", -1, "a cancelled task ran");
    return HYBRID_STATUS_OK;
}

static void conf_noop_drop(void *user) { (void)user; }

static void conf_schedule(void) {
    if (!conf_usable("hybrid.scheduler", "schedule")) {
        conf_line("note: owner and stale-context cases not run: the host offers no scheduler");
        return;
    }
    const HybridScheduler *sched = (const HybridScheduler *)conf_table("hybrid.scheduler");
    HybridTaskSpec spec;
    memset(&spec, 0, sizeof spec);
    spec.size = sizeof spec;
    spec.owner.kind = HYBRID_OWNER_GLOBAL;
    spec.delay_ticks = 1;
    spec.run = conf_task_global;
    spec.drop = conf_noop_drop;
    uint64_t id = 0;
    atomic_store(&conf_tasks_pending, 1);
    if (sched->schedule(self, &spec, &id) != HYBRID_STATUS_OK) {
        conf_violation(conf_fn("hybrid.scheduler", "schedule"), "enable", -1, "refuses a task of the global owner");
        atomic_store(&conf_tasks_pending, 0);
    }
    if (conf_have_world) {
        spec.owner.kind = HYBRID_OWNER_WORLD;
        spec.owner.world = conf_world_handle;
        spec.run = conf_task_world;
        atomic_fetch_add(&conf_tasks_pending, 1);
        if (sched->schedule(self, &spec, &id) != HYBRID_STATUS_OK) {
            conf_violation(conf_fn("hybrid.scheduler", "schedule"), "enable", -1, "refuses a task on the owner of a listed world");
            conf_tasks_finished();
        }
    } else {
        conf_line("note: context functions not run in an owning context: the host lists no world");
    }
    /* A cancelled task never runs; its user data is dropped once. */
    if (conf_usable("hybrid.scheduler", "cancel")) {
        ConfCall c;
        conf_init_call(&c, conf_fn("hybrid.scheduler", "cancel"), CONF_PLAIN, "enable", NULL);
        spec.owner.kind = HYBRID_OWNER_GLOBAL;
        spec.delay_ticks = 1000000;
        spec.run = conf_task_never;
        spec.drop = conf_drop;
        spec.user = conf_user(&c);
        if (sched->schedule(self, &spec, &id) == HYBRID_STATUS_OK) {
            atomic_store(&conf_tokens[c.tokens[0]].state, CONF_TOKEN_ACCEPTED);
            HybridStatus s = sched->cancel(self, id);
            if (s != HYBRID_STATUS_OK) {
                conf_violation(c.fn, "enable", -1, "cancelling a scheduled task answered %d", (int)s);
            } else {
                conf_removed_token(c.tokens[0]);
            }
        } else {
            atomic_store(&conf_tokens[c.tokens[0]].state, CONF_TOKEN_REFUSED);
        }
    }
}

/* ---- Declarations and summary ---- */

static char *conf_declared;
static size_t conf_declared_len;

#if defined(_WIN32)
#define CONF_PATH_SEPARATOR ';'
#else
#define CONF_PATH_SEPARATOR ':'
#endif

static void conf_read_declared(void) {
    const char *paths = getenv("HYBRID_CONFORMANCE_DECLARED");
    while (paths != NULL && *paths != 0) {
        const char *end = strchr(paths, CONF_PATH_SEPARATOR);
        size_t n = end ? (size_t)(end - paths) : strlen(paths);
        char path[1024];
        snprintf(path, sizeof path, "%.*s", (int)n, paths);
        paths = end ? end + 1 : NULL;
        if (n == 0) {
            continue;
        }
        FILE *f = fopen(path, "rb");
        if (f == NULL) {
            conf_violation(-1, "load", -1, "cannot read the declaration file %s", path);
            continue;
        }
        char chunk[4096];
        size_t got;
        while ((got = fread(chunk, 1, sizeof chunk, f)) > 0) {
            char *grown = (char *)realloc(conf_declared, conf_declared_len + got + 2);
            if (grown == NULL) {
                break;
            }
            conf_declared = grown;
            memcpy(conf_declared + conf_declared_len, chunk, got);
            conf_declared_len += got;
        }
        fclose(f);
        if (conf_declared != NULL) {
            conf_declared[conf_declared_len++] = '\n';
            conf_declared[conf_declared_len] = 0;
        }
    }
}

/* Whether the declaration has the line `name` (after trimming blanks and comments). */
static int conf_declares(const char *name) {
    if (conf_declared == NULL) {
        return 0;
    }
    const char *p = conf_declared;
    while (*p) {
        const char *end = strchr(p, '\n');
        size_t n = end ? (size_t)(end - p) : strlen(p);
        const char *hash = memchr(p, '#', n);
        size_t m = hash ? (size_t)(hash - p) : n;
        while (m > 0 && (p[m - 1] == ' ' || p[m - 1] == '\t' || p[m - 1] == '\r')) {
            m--;
        }
        size_t s = 0;
        while (s < m && (p[s] == ' ' || p[s] == '\t')) {
            s++;
        }
        if (m - s == strlen(name) && memcmp(p + s, name, m - s) == 0) {
            return 1;
        }
        p += end ? n + 1 : n;
    }
    return 0;
}

/* Whether the declaration names the function (exactly or as `interface.*`). */
static int conf_is_declared(int fn) {
    char full[160], wild[160];
    snprintf(full, sizeof full, "%s.%s", conf_iface_name(fn), conf_fn_name(fn));
    snprintf(wild, sizeof wild, "%s.*", conf_iface_name(fn));
    return conf_declares(full) || conf_declares(wild);
}

static void conf_summary(const char *phase) {
    int counts[3][4] = {{0}};
    int undeclared = 0, stale = 0;
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        ConfResult *r = &conf_results[fn];
        int tier = conf_functions[fn].tier;
        const char *state;
        int k;
        if (r->absent) {
            state = "absent";
            k = 2;
        } else if (r->null_slot) {
            state = "null-slot";
            k = 3;
        } else if (atomic_load(&r->answered) == 0) {
            state = "unsupported";
            k = 1;
        } else {
            state = "implemented";
            k = 0;
        }
        counts[tier][k]++;
        int declared = conf_is_declared(fn);
        if (k == 0 && declared) {
            stale++;
            conf_violation(fn, phase, -1, "declared as not offered, but it answers");
        } else if (k != 0 && !declared) {
            undeclared++;
            conf_violation(fn, phase, -1, "%s and not declared", state);
        }
        conf_line("function %s.%s %s %s calls %d violations %d%s", conf_iface_name(fn), conf_fn_name(fn), conf_tier_names[tier], state,
                  atomic_load(&r->calls), atomic_load(&r->violations), declared ? " declared" : "");
    }
    int total = 0, implemented = 0;
    for (int t = 0; t < 3; t++) {
        int n = counts[t][0] + counts[t][1] + counts[t][2] + counts[t][3];
        total += n;
        implemented += counts[t][0];
        conf_line("tier %s: %d functions, implemented %d, unsupported %d, absent %d, null slots %d", conf_tier_names[t], n,
                  counts[t][0], counts[t][1], counts[t][2], counts[t][3]);
    }
    int offered = 0;
    for (int i = 0; i < CONF_INTERFACES; i++) {
        offered += conf_tables[i] != NULL;
    }
    char line[256];
    snprintf(line, sizeof line, "conformance: %d of %d interfaces offered, %d of %d functions implemented, %d not offered and undeclared",
             offered, CONF_INTERFACES, implemented, total, undeclared);
    conf_line("%s", line);
    conf_log(line);
    (void)stale;
}

static void conf_verdict(void) {
    int v = atomic_load(&conf_violation_count);
    char line[128];
    if (v == 0) {
        snprintf(line, sizeof line, "verdict: pass");
    } else {
        snprintf(line, sizeof line, "verdict: FAIL (%d violations)", v);
    }
    conf_line("%s", line);
    char message[160];
    snprintf(message, sizeof message, "conformance %s", line);
    conf_log(message);
    conf_verdict_written = 1;
    conf_violations_at_verdict = v;
}

/* Drops and callbacks after `disable` still count: a late violation changes the verdict. */
static void conf_at_exit(void) {
    if (conf_verdict_written && atomic_load(&conf_violation_count) != conf_violations_at_verdict) {
        conf_line("late violations after disable");
        conf_verdict();
    }
}

/* ---- Hooks ---- */

static void conf_open_report(void) {
    const char *path = getenv("HYBRID_CONFORMANCE_OUT");
    char dir[1024];
    char joined[1100];
    if ((path == NULL || *path == 0) && conf_usable("hybrid.lifecycle", "data_dir")) {
        const HybridLifecycle *life = (const HybridLifecycle *)conf_table("hybrid.lifecycle");
        HybridStrBuf out = {(uint8_t *)dir, sizeof dir - 1, 0};
        if (life->data_dir(self, &out) == HYBRID_STATUS_OK && out.len < sizeof dir) {
            dir[out.len] = 0;
            snprintf(joined, sizeof joined, "%s%sconformance-report.txt", dir,
                     out.len > 0 && (dir[out.len - 1] == '/' || dir[out.len - 1] == '\\') ? "" : "/");
            path = joined;
        }
    }
    if (path != NULL && *path != 0) {
        conf_report = fopen(path, "w");
    }
    char message[1200];
    snprintf(message, sizeof message, "conformance: report in %s", conf_report != NULL ? path : "standard error");
    conf_log(message);
}

/* Loads and enables of the plugin: a host may restart it (disable, load and enable again). */
static int conf_lifecycles;

static HybridStatus conf_load(const HybridHostRoot *host, HybridPluginId plugin) {
    root = host;
    self = plugin;
    if (conf_lifecycles++ > 0) {
        conf_line("load again: the host restarted the plugin");
        conf_reenter("restart-load");
        return HYBRID_STATUS_OK;
    }
    atexit(conf_at_exit);
    conf_start_thread(conf_watchdog, 0);
    for (int i = 0; i < CONF_INTERFACES; i++) {
        uint16_t minor = 0;
        conf_tables[i] = root->interface(self, conf_s(conf_interfaces[i].name), conf_interfaces[i].major, 0, &minor);
    }
    conf_open_report();
    conf_line("conformance plugin for the plugin ABI %d.x, %d interfaces, %d functions; host root %u.%u", 1, CONF_INTERFACES,
              CONF_FUNCTIONS, root->abi_major, root->abi_minor);
    conf_read_declared();
    conf_check_root();
    conf_discover();
    conf_run_plugin_functions("load");
    conf_check_last_error();
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_enable(HybridContext *ctx) {
    if (conf_lifecycles > 1) {
        conf_line("enable again after the restart");
        conf_reenter("restart-enable");
        return HYBRID_STATUS_OK;
    }
    conf_discover();
    conf_discover_world();
    conf_line("enable: world %s, stone key %u, stone state %u", conf_have_world ? "found" : "none", conf_stone, conf_stone_state);
    conf_run_plugin_functions("enable");
    for (int fn = 0; fn < CONF_FUNCTIONS; fn++) {
        if (conf_first_is_ctx(fn)) {
            conf_run(fn, CONF_PLAIN, "enable", ctx);
        }
    }
    int threads = 1;
    if (conf_declares("!threads")) {
        conf_line("declared: the host takes no [global] calls from other threads while a callback runs; thread cases not run");
    } else {
        threads = conf_run_threads(conf_thread_calls, 60);
    }
    if (threads == 0) {
        conf_violation(-1, "enable", CONF_THREAD,
                       "[global] calls from other threads did not return within 60 s while a callback ran (the host serialises them "
                       "onto the thread of the callback)");
    } else if (threads < 0) {
        conf_line("note: could not start all threads");
    }
    conf_scenarios();
    conf_unsubscribe_scenario();
    conf_structure_scenario();
    conf_physics_batch_scenario();
    conf_stale_ctx = ctx;
    conf_schedule();
    conf_log("conformance: enabled");
    return HYBRID_STATUS_OK;
}

static HybridStatus conf_disable(HybridContext *ctx) {
    (void)ctx;
    if (atomic_load(&conf_tasks_pending) > 0) {
        conf_line("note: the tasks did not run before disable");
        if (conf_stale_ctx != NULL) {
            conf_run_stale_ctx("disable");
        }
    }
    for (int i = 0; i < conf_removed_len; i++) {
        ConfToken *k = &conf_tokens[conf_removed[i]];
        if (atomic_load(&k->drops) != 1) {
            conf_violation(k->fn, "disable", -1, "the user data of a removed registration was dropped %d times by disable (once expected)",
                           atomic_load(&k->drops));
        }
    }
    /* A host that disables the plugin under a lock (a restart, the shutdown) deadlocks here. */
    conf_reenter("disable");
    conf_structure_summary();
    conf_physics_batch_summary();
    conf_summary("disable");
    conf_verdict();
    return HYBRID_STATUS_OK;
}

static HybridPluginInfo conf_info;

CONF_EXPORT const HybridPluginInfo *hybrid_plugin_abi(void) {
    conf_info.size = sizeof conf_info;
    conf_info.abi_major = 1;
    conf_info.abi_minor = 0;
    conf_info.panic_strategy = HYBRID_PANIC_STRATEGY_UNWIND;
    conf_info.sdk_version = conf_s("conformance-c");
    conf_info.target = conf_s(HYBRID_TARGET);
    conf_info.flags = HYBRID_PLUGIN_FLAG_CONCURRENT;
    conf_info.load = conf_load;
    conf_info.enable = conf_enable;
    conf_info.disable = conf_disable;
    return &conf_info;
}
