#define RC_RECOVERY_DEVELOPMENT
#define plugin_init recovery_lobby_init
#include "reflexcore_lobby.sma"
#undef plugin_init
#include "observe_recovery.inc"

public plugin_init()
{
    recovery_lobby_init();
    register_srvcmd("rc_recovery_practice","recovery_practice");
}
