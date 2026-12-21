// The obstruction command and callbacks exist only in this test build.
#define REFLEX_OBSTRUCTION_PROBE
#define plugin_init obstruction_lobby_init
#include "reflexcore_lobby.sma"
#undef plugin_init
#include "recovery_obstruction.inc"

public plugin_init()
{
    obstruction_lobby_init();
    register_srvcmd("rc_approach_practice","recovery_obstruction");
}
