/*
 * A plugin in C: greets players when they join, through the C header of the plugin ABI.
 *
 * Build it as a shared library next to its plugin.toml, with the target triple of the server
 * (the one `hybrid --version` prints):
 *
 *   cc -shared -fPIC -O2 -I <hybrid>/crates/hybrid-abi/include \
 *      -DSOUL_TARGET='"x86_64-unknown-linux-gnu"' -o libhello_c.so hello.c
 */

#include <string.h>

#include "hybrid.h"

#ifndef SOUL_TARGET
#error "define SOUL_TARGET as the server's target triple"
#endif

static const SoulHostRoot *root;
static SoulPluginId self;
static const SoulPlayers *players;
static const SoulEvents *events;

static SoulStr str(const char *s) {
    SoulStr out = { (const uint8_t *)s, strlen(s) };
    return out;
}

static SoulStatus on_join(void *user, SoulContext *ctx, SoulEventHeader *header) {
    (void)user;
    (void)ctx;
    const SoulPlayerJoinEvent *join = (const SoulPlayerJoinEvent *)header;
    SoulText text = { str("Hello from C!"), SOUL_TEXT_FORMAT_PLAIN };
    return players->send_message(self, join->player, text);
}

static SoulStatus load(const SoulHostRoot *host, SoulPluginId plugin) {
    root = host;
    self = plugin;
    uint16_t minor = 0;
    players = root->interface(plugin, str(SOUL_PLAYERS_NAME), SOUL_PLAYERS_MAJOR, SOUL_PLAYERS_MINOR, &minor);
    events = root->interface(plugin, str(SOUL_EVENTS_NAME), SOUL_EVENTS_MAJOR, SOUL_EVENTS_MINOR, &minor);
    if (players == NULL || events == NULL) {
        return SOUL_STATUS_UNSUPPORTED;
    }
    SoulSubscribeSpec spec = {
        sizeof(SoulSubscribeSpec), SOUL_EVENT_PLAYER_JOIN, 0, 0, on_join, NULL, NULL,
    };
    uint64_t handler = 0;
    return events->subscribe(plugin, &spec, &handler);
}

static SoulStatus lifecycle(SoulContext *ctx) {
    (void)ctx;
    return SOUL_STATUS_OK;
}

const SoulPluginInfo *hybrid_plugin_abi(void) {
    static SoulPluginInfo info;
    info.size = sizeof(SoulPluginInfo);
    info.abi_major = 1;
    info.abi_minor = 0;
    info.panic_strategy = SOUL_PANIC_STRATEGY_UNWIND;
    info.data_version = 0;
    info.sdk_version = str("c");
    info.target = str(SOUL_TARGET);
    info.flags = 0;
    info.load = load;
    info.enable = lifecycle;
    info.disable = lifecycle;
    info.save_state = NULL;
    info.restore_state = NULL;
    return &info;
}
