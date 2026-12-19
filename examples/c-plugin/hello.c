/*
 * A plugin in C: greets players when they join, through the C header of the plugin ABI.
 *
 * Build it as a shared library next to its plugin.toml, with the target triple of the server
 * (the one `hybrid --version` prints):
 *
 *   cc -shared -fPIC -O2 -I <hybrid>/crates/hybrid-abi/include \
 *      -DHYBRID_TARGET='"x86_64-unknown-linux-gnu"' -o libhello_c.so hello.c
 */

#include <string.h>

#include "hybrid.h"

#ifndef HYBRID_TARGET
#error "define HYBRID_TARGET as the server's target triple"
#endif

static const HybridHostRoot *root;
static HybridPluginId self;
static const HybridPlayers *players;
static const HybridEvents *events;

static HybridStr str(const char *s) {
    HybridStr out = { (const uint8_t *)s, strlen(s) };
    return out;
}

static HybridStatus on_join(void *user, HybridContext *ctx, HybridEventHeader *header) {
    (void)user;
    (void)ctx;
    const HybridPlayerJoinEvent *join = (const HybridPlayerJoinEvent *)header;
    HybridText text = { str("Hello from C!"), HYBRID_TEXT_FORMAT_PLAIN };
    return players->send_message(self, join->player, text);
}

static HybridStatus load(const HybridHostRoot *host, HybridPluginId plugin) {
    root = host;
    self = plugin;
    uint16_t minor = 0;
    players = root->interface(plugin, str(HYBRID_PLAYERS_NAME), HYBRID_PLAYERS_MAJOR, HYBRID_PLAYERS_MINOR, &minor);
    events = root->interface(plugin, str(HYBRID_EVENTS_NAME), HYBRID_EVENTS_MAJOR, HYBRID_EVENTS_MINOR, &minor);
    if (players == NULL || events == NULL) {
        return HYBRID_STATUS_UNSUPPORTED;
    }
    HybridSubscribeSpec spec = {
        sizeof(HybridSubscribeSpec), HYBRID_EVENT_PLAYER_JOIN, 0, 0, on_join, NULL, NULL,
    };
    uint64_t handler = 0;
    return events->subscribe(plugin, &spec, &handler);
}

static HybridStatus lifecycle(HybridContext *ctx) {
    (void)ctx;
    return HYBRID_STATUS_OK;
}

const HybridPluginInfo *hybrid_plugin_abi(void) {
    static HybridPluginInfo info;
    info.size = sizeof(HybridPluginInfo);
    info.abi_major = 1;
    info.abi_minor = 0;
    info.panic_strategy = HYBRID_PANIC_STRATEGY_UNWIND;
    info.data_version = 0;
    info.sdk_version = str("c");
    info.target = str(HYBRID_TARGET);
    info.flags = 0;
    info.load = load;
    info.enable = lifecycle;
    info.disable = lifecycle;
    info.save_state = NULL;
    info.restore_state = NULL;
    return &info;
}
