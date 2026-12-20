/* SPDX-License-Identifier: Apache-2.0
 * Load once. Exercise the binary interface, including recovery from a failed start. */
#ifndef _WIN32
#define _POSIX_C_SOURCE 200809L
#include <dlfcn.h>
#include <time.h>
#else
#include <windows.h>
#undef interface
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdatomic.h>
#include "hybrid_embed.h"

static const SoulEmbedRoot *root;
static const SoulEmbedServer *srv;
static const SoulEmbedConnections *con;
static SoulStr empty;
static atomic_int notified, rejected;

static void fail(const char *what, int line) {
    uint8_t bytes[4096];
    SoulStrBuf error = {bytes, sizeof bytes, 0};
    if (root) root->last_error(&error);
    fprintf(stderr, "line %d: %s (%.*s)\n", line, what,
            (int)(error.len < sizeof bytes ? error.len : sizeof bytes), bytes);
    exit(1);
}
#define CHECK(x) do { if (!(x)) fail(#x, __LINE__); } while (0)
static SoulStr str(const char *s) { return (SoulStr){(const uint8_t *)s, strlen(s)}; }

static void check_abi(SoulEmbedAbiFn entry) {
    CHECK(entry && !entry(0));
    root = entry(SOUL_EMBED_ABI_MAJOR);
    CHECK(root && root == entry(1) && root->size >= sizeof *root && root->abi_major == 1);
    CHECK(!root->interface(str("unknown"), 1, 0));
    CHECK(!root->interface(str(SOUL_EMBED_SERVER_NAME), 1, UINT16_MAX));
    srv = root->interface(str(SOUL_EMBED_SERVER_NAME), 1, 0);
    con = root->interface(str(SOUL_EMBED_CONNECTIONS_NAME), 1, 0);
    CHECK(srv && con && srv->size >= sizeof *srv && con->size >= sizeof *con);
#include "embed_cases.h"
    SoulStrBuf error = {0};
    CHECK(root->last_error(&error) == SOUL_STATUS_BUFFER_TOO_SMALL && error.len);
}

static void wake(void *user) { (void)user; atomic_store(&notified, 1); }
static void event(void *user, uint32_t state, SoulStr reason) {
    (void)user; (void)reason;
    if (state == SOUL_EMBED_STATE_READY)
        atomic_store(&rejected, srv->stop(0, 0) == SOUL_STATUS_WRONG_PHASE);
}

static void login(SoulInstance id) {
    SoulConnOptions o = {0};
    o.size = sizeof o;
    o.name = str("Host");
    o.uuid.lo = 1;
    SoulConn c;
    CHECK(con->open(id, &o, &c) == 0);
    atomic_store(&notified, 0);
    CHECK(con->set_wakeup(c, wake, NULL) == 0);
    uint8_t data[512] = {0};
    size_t i = 2, n;
    uint32_t v = root->protocol;
    do {
        data[i++] = (uint8_t)((v & 127) | (v > 127 ? 128 : 0));
        v >>= 7;
    } while (v);
    data[i++] = 1; data[i++] = 'x'; data[i++] = 0; data[i++] = 1; data[i++] = 2;
    data[0] = (uint8_t)(i - 1);
    data[i++] = 22; data[i++] = 0; data[i++] = 4;
    memcpy(data + i, "Host", 4); i += 4;
    i += 16; data[i - 1] = 1;
    CHECK(con->write(c, data, i, &n) == 0 && n == i);
    for (int j = 0; j < 3000 && !atomic_load(&notified); ++j) {
#ifdef _WIN32
        Sleep(10);
#else
        nanosleep(&(struct timespec){0, 10000000}, NULL);
#endif
    }
    CHECK(atomic_load(&notified));
    CHECK(con->read(c, NULL, 0, &n) == SOUL_STATUS_BUFFER_TOO_SMALL && n <= sizeof data);
    CHECK(con->read(c, data, sizeof data, &n) == 0 && n > 18);
    CHECK(data[0] + 1u == n && data[1] == 2 && data[17] == 1); /* login_finished */
    CHECK(con->close(c, empty) == 0);
    CHECK(con->close(c, empty) == SOUL_STATUS_NOT_FOUND);
}

static long resident_kib(void) {
#ifdef __linux__
    FILE *f = fopen("/proc/self/status", "r");
    char line[256];
    long kib = 0;
    CHECK(f);
    while (fgets(line, sizeof line, f))
        if (sscanf(line, "VmRSS: %ld", &kib) == 1) break;
    fclose(f);
    CHECK(kib > 0);
    return kib;
#else
    return 0;
#endif
}

int main(int argc, char **argv) {
    CHECK(argc >= 2);
#ifdef _WIN32
    HMODULE library = LoadLibraryA(argv[1]);
    CHECK(library);
    check_abi((SoulEmbedAbiFn)(void *)GetProcAddress(library, "hybrid_embed_abi"));
#else
    void *library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!library) fprintf(stderr, "%s\n", dlerror());
    CHECK(library);
    check_abi((SoulEmbedAbiFn)dlsym(library, "hybrid_embed_abi"));
#endif
    SoulStartOptions o = {0};
    SoulInstance id, other;
    o.server_dir = str("world-a");
    o.cache_dir = str("cache");
    o.worker_threads = 2;
    o.memory_limit_mib = 1024;
    o.event = event;
    CHECK(srv->start(&o, &id) == SOUL_STATUS_INVALID_ARGUMENT);
    o.size = sizeof o;
    CHECK(srv->start(&o, &id) == SOUL_STATUS_DENIED);
    o.eula_accepted = 1;
    o.server_jar = str("absent.jar");
    CHECK(srv->start(&o, &id) == 0);
    CHECK(srv->wait_ready(id, 120000) == SOUL_STATUS_CRASHED);
    CHECK(srv->stop(id, 60000) == 0 && srv->release(id) == 0);
    o.server_jar = argc > 2 ? str(argv[2]) : empty;
    SoulKeyValue props[] = {
        {sizeof(SoulKeyValue), str("HYBRID_LEVEL_TYPE"), str("minecraft:flat"), empty},
        {sizeof(SoulKeyValue), str("HYBRID_VIEW_DISTANCE"), str("2"), empty},
    };
    o.properties = (SoulItems_KeyValue){props, 2};
    long baseline = 0;
    for (int cycle = 0; cycle < 5; ++cycle) {
        uint32_t state;
        uint16_t port;
        o.server_dir = str(cycle % 2 ? "world-b" : "world-a");
        CHECK(srv->start(&o, &id) == 0);
        CHECK(srv->start(&o, &other) == SOUL_STATUS_BUSY);
        CHECK(srv->wait_ready(id, 180000) == 0 && atomic_load(&rejected));
        CHECK(srv->local_port(id, &port) == SOUL_STATUS_NOT_FOUND);
        CHECK(srv->release(id) == SOUL_STATUS_WRONG_PHASE);
        login(id);
        CHECK(srv->stop(id, 60000) == 0);
        CHECK(srv->state(id, &state) == 0 && state == SOUL_EMBED_STATE_STOPPED);
        CHECK(srv->release(id) == 0 && srv->state(id, &state) == SOUL_STATUS_NOT_FOUND);
        long rss = resident_kib();
        printf("cycle %d, resident %ld KiB\n", cycle + 1, rss);
        if (cycle == 1) baseline = rss;
        if (cycle == 4) CHECK(rss <= baseline + 64 * 1024);
    }
    return 0;
}
