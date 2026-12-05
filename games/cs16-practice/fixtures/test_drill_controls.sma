// Offline module test. Player slot 3 is a connected fake client with userid 33.
// The VM supplies those three player queries and standard float comparison.
#include "reflexcore_lobby.sma"

main() {
    g_round=1;
    g_reflex=2;
    g_reflex_userid=22;
    g_player_life[g_reflex]=5;
    g_practice_target[3]=33;
    if (!practice_fire_allowed(3,10.0) || practice_quick_turn(3)) return __LINE__;
    g_practice_owner=1;
    g_practice_reflex=g_reflex_userid;
    g_practice_round=g_round;
    if (!active_aim_drill() || practice_fire_allowed(3,10.0)) return __LINE__;
    g_practice_fire_life=5;
    g_practice_fire_until=12.0;
    if (practice_fire_allowed(4,10.0) || practice_fire_allowed(3,12.0)) return __LINE__;
    if (consume_practice_trigger(11.0,12,12) || consume_practice_trigger(11.0,12,-1)) return __LINE__;
    if (!practice_fire_allowed(3,11.0) || !consume_practice_trigger(11.0,12,11)) return __LINE__;
    if (practice_fire_allowed(3,11.0) || consume_practice_trigger(11.0,12,11)) return __LINE__;
    g_practice_fire_until=20.0;
    g_player_life[g_reflex]++;
    if (practice_fire_allowed(3,11.0) || consume_practice_trigger(11.0,12,11)) return __LINE__;
    g_practice_auto_fire=true;
    g_practice_fast_turn=true;
    if (!practice_fire_allowed(3,11.0) || !practice_quick_turn(3) || practice_quick_turn(4)) return __LINE__;
    g_practice_target[3]=99;
    if (practice_fire_allowed(3,11.0) || practice_quick_turn(3)) return __LINE__;
    g_round++;
    if (active_aim_drill() || practice_quick_turn(3)) return __LINE__;
    if (g_hop_actor || practice_hop(12.0,200.0,false)) return __LINE__;
    g_hop_actor=22;
    if (!practice_round() || practice_hop(12.0,200.0,true) || practice_hop(12.0,80.0,false)) return __LINE__;
    reset_actor_hop();
    if (g_hop_actor || g_hop_owner || g_hop_round!=g_round) return __LINE__;
    return 0;
}
