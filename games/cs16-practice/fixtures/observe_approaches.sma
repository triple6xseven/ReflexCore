// Standalone fixture. Compile the exact lobby dependency graph without adding
// a fixture command to the ordinary lobby or any owner package.
#define plugin_init approach_lobby_init
#include "reflexcore_lobby.sma"
#undef plugin_init
#include "observe_approaches.inc"

public plugin_init()
{
    approach_lobby_init();
    register_srvcmd("rc_approach_practice","approach_practice");
}
