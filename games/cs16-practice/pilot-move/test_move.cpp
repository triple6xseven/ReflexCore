// Tests the same callbacks that the Metamod loader registers.
#include "pilot_move.cpp"
#ifdef NDEBUG
#error The movement contract checks require enabled assertions.
#endif
#include <assert.h>

namespace {
cvar_t stamp{}, lan{}, enabled{}, api{}, ack{};
edict_t player{};
playermove_t pm{};
usercmd_t request{};
int currentUser = 7;
cvar_t *findVar(const char *name) {
    if (!strcmp(name, "sv_lan")) return &lan;
    if (!strcmp(name, "rc_lobby_listen")) return &enabled;
    if (!strcmp(name, "rc_pilot_move_stamp")) return &stamp;
    if (!strcmp(name, "rc_pilot_move_api")) return &api;
    if (!strcmp(name, "rc_pilot_move_ack")) return &ack;
    return nullptr;
}
void publish(const char *name, float value) { findVar(name)->value = value; }
int indexOf(const edict_t *) { return 1; }
int userId(edict_t *) { return currentUser; }
int listenHost() { return 0; }
void start() {
    beginCommand(&player, &request, 0);
    stamp.value += 32;
    sampleCommand(&player, &request, 0);
    pm.cmd.forwardmove = 0;
}
}

int main() {
    meta_globals_t globals{};
    META_FUNCTIONS hooks{};
    assert(Meta_Attach(PT_STARTUP, &hooks, &globals, nullptr));
    engine.pfnCVarGetPointer = findVar;
    engine.pfnCVarSetFloat = publish;
    engine.pfnIndexOfEdict = indexOf;
    engine.pfnGetPlayerUserId = userId;
    engine.pfnIsDedicatedServer = listenHost;
    lan.value = enabled.value = 1;
    player.v.health = 100;
    player.v.flags = FL_CLIENT;
    player.serialnumber = 123;
    request.msec = pm.cmd.msec = 10;
    request.forwardmove = 180;
    request.viewangles[1] = 45;
    pm.server = TRUE;
    sampleCommand(&player, &request, 0);
    assert(api.value == 1 && ack.value == 0);
    start(); applyMove(&pm, 1);
    assert(pm.cmd.forwardmove == 180 && pm.cmd.viewangles[1] == 45 && globals.mres == MRES_HANDLED && ack.value == stamp.value);
    pm.cmd.forwardmove = 0;
    applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    start(); endCommand(&player); applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    start(); ++currentUser; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    start(); ++player.serialnumber; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    start(); ++pm.player_index; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); --pm.player_index;
    start(); enabled.value = 0; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); enabled.value = 1;
    start(); pm.dead = TRUE; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); pm.dead = FALSE;
    start(); pm.spectator = 1; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); pm.spectator = 0;
    start(); ++pm.cmd.msec; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); --pm.cmd.msec;
    start(); applyMove(&pm, 0); assert(pm.cmd.forwardmove == 0);
    start(); lan.value = 0; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0); lan.value = 1;
    start(); stamp.value = 0; applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    beginCommand(&player, &request, 0); sampleCommand(&player, &request, 0);
    applyMove(&pm, 1); assert(pm.cmd.forwardmove == 0);
    puts("PASS: engine callback handoff, replay, owner, life, slot, scope, withdrawal and unchanged human command.");
    return 0;
}
