// ReflexCore server plugin. See README.md for SDK terms and build inputs.
#include <extdll.h>
#include <meta_api.h>
#include <pm_defs.h>
#include <string.h>

namespace {
enginefuncs_t engine;
struct Move {
    edict_t *player;
    int userid, slot, serial, stamp;
    usercmd_t command;
};
Move pending{};
int lastStamp = -1;
cvar_t *stampVar, *lanVar, *optInVar, *apiVar, *ackVar;
meta_globals_t *meta;

int currentStamp() {
    if (!stampVar) stampVar = engine.pfnCVarGetPointer("rc_pilot_move_stamp");
    const float value = stampVar ? stampVar->value : 0;
    return value >= 32 && value < 65536 * 32 && static_cast<int>(value) == value
        ? static_cast<int>(value) : 0;
}

bool ownedServer() {
    if (!lanVar) lanVar = engine.pfnCVarGetPointer("sv_lan");
    if (!optInVar) optInVar = engine.pfnCVarGetPointer(
        engine.pfnIsDedicatedServer() ? "rc_lobby_studio" : "rc_lobby_listen");
    return lanVar && lanVar->value == 1 && optInVar && optInVar->value == 1;
}

void clearMove() {
    pending = {};
    meta->mres = MRES_IGNORED;
}

void resetMap() {
    clearMove();
    lastStamp = -1;
    if (apiVar) engine.pfnCVarSetFloat("rc_pilot_move_api", 0);
    stampVar = lanVar = optInVar = apiVar = ackVar = nullptr;
}

void beginCommand(const edict_t *, const usercmd_t *, unsigned int) { clearMove(); }
void endCommand(const edict_t *) { clearMove(); }

void sampleCommand(const edict_t *player, const usercmd_t *command, unsigned int) {
    clearMove();
    if (!apiVar) apiVar = engine.pfnCVarGetPointer("rc_pilot_move_api");
    if (!ackVar) ackVar = engine.pfnCVarGetPointer("rc_pilot_move_ack");
    if (!apiVar || !ackVar) return;
    if (apiVar->value != 1 && ownedServer()) engine.pfnCVarSetFloat("rc_pilot_move_api", 1);
    const int stamp = currentStamp();
    const int previous = lastStamp;
    lastStamp = stamp;
    if (!stamp || previous < 0 || stamp == previous || !player || !command || !ownedServer()) return;
    const int slot = engine.pfnIndexOfEdict(player);
    if (slot != (stamp % 32) + 1 || (!engine.pfnIsDedicatedServer() && slot != 1) ||
        player->free || player->v.deadflag || player->v.health <= 0 ||
        (player->v.flags & FL_FAKECLIENT) || !(player->v.flags & FL_CLIENT)) return;
    if (!(command->forwardmove >= 0 && command->forwardmove <= 180) ||
        !(fabs(command->sidemove) <= 1 && fabs(command->upmove) <= 1) ||
        !(fabs(command->viewangles[0]) <= 90 && fabs(command->viewangles[1]) <= 360)) return;
    auto entity = const_cast<edict_t *>(player);
    const int userid = engine.pfnGetPlayerUserId(entity);
    if (userid <= 0) return;
    pending = {entity, userid, slot, player->serialnumber, stamp, *command};
}

void applyMove(playermove_t *move, int server) {
    const Move input = pending;
    clearMove(); // Consumption precedes validation, including a refused callback.
    if (!input.player || !server || !move || !move->server || move->dead || move->spectator ||
        move->player_index != input.slot - 1 || move->cmd.msec != input.command.msec ||
        input.player->free || input.player->serialnumber != input.serial || input.player->v.deadflag ||
        engine.pfnGetPlayerUserId(input.player) != input.userid || currentStamp() != input.stamp ||
        !ownedServer()) return;
    move->cmd.forwardmove = input.command.forwardmove;
    move->cmd.viewangles[0] = input.command.viewangles[0];
    move->cmd.viewangles[1] = input.command.viewangles[1];
    engine.pfnCVarSetFloat("rc_pilot_move_ack", static_cast<float>(input.stamp));
    meta->mres = MRES_HANDLED; // The game's own PM_Move still runs once.
}

int movementTable(DLL_FUNCTIONS *table, int *version) {
    if (!table || !version || *version != INTERFACE_VERSION) return FALSE;
    *table = {};
    table->pfnCmdStart = beginCommand;
    table->pfnCmdEnd = endCommand;
    table->pfnPM_Move = applyMove;
    table->pfnServerDeactivate = resetMap;
    return TRUE;
}

int commandTable(DLL_FUNCTIONS *table, int *version) {
    if (!table || !version || *version != INTERFACE_VERSION) return FALSE;
    *table = {};
    table->pfnCmdStart = sampleCommand;
    return TRUE;
}
}

plugin_info_t Plugin_info = {META_INTERFACE_VERSION, "ReflexCore Pilot Movement", "1.0", "2026-12-04",
    "ReflexCore", "https://github.com/triple6xseven/ReflexCore", "RC_PILOT", PT_STARTUP, PT_CHANGELEVEL};

extern "C" void WINAPI GiveFnptrsToDll(enginefuncs_t *functions, globalvars_t *) { engine = *functions; }
C_DLLEXPORT int Meta_Query(const char *version, plugin_info_t **info, mutil_funcs_t *) {
    if (!version || strcmp(version, META_INTERFACE_VERSION) != 0 || !info) return FALSE;
    *info = &Plugin_info;
    return TRUE;
}
C_DLLEXPORT int Meta_Attach(PLUG_LOADTIME, META_FUNCTIONS *table, meta_globals_t *globals, gamedll_funcs_t *) {
    if (!table || !globals) return FALSE;
    meta = globals;
    *table = {};
    table->pfnGetEntityAPI2 = movementTable;
    table->pfnGetEntityAPI2_Post = commandTable;
    return TRUE;
}
C_DLLEXPORT int Meta_Detach(PLUG_LOADTIME, PL_UNLOAD_REASON) {
    resetMap();
    return TRUE;
}
