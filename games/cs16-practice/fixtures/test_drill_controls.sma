// Exercise the production guard without a game client or external VM callbacks.
#include <float>
new g_reflex,g_reflex_userid,g_round,g_player_life[6],g_leader_userid[6];
new bool:g_hold[6],bool:g_look_fixed[6],Float:g_jump_until[6];
new g_owner=11;
is_user_connected(id) { return id==1 || id==3; }
is_user_bot(id) { return id==3; }
get_user_userid(id) { return id==1 ? g_owner : 33; }
#include "reflexcore_lobby_practice_guard.inc"

main() {
    g_round=1;
    g_reflex=2;
    g_reflex_userid=22;
    g_player_life[g_reflex]=5;
    g_practice_target[3]=33;
    bind_practice_menu(1,7);
    g_practice_revision++;
    if(consume_practice_menu(1,7)) return __LINE__;
    bind_practice_menu(1,8);
    g_owner=14;
    if(consume_practice_menu(1,8)) return __LINE__;
    g_owner=11;
    bind_practice_menu(1,9);
    if(consume_practice_menu(1,8) || !consume_practice_menu(1,9) || consume_practice_menu(1,9)) return __LINE__;
    if (!practice_fire_allowed(g_reflex,3,10.0) || practice_quick_turn(g_reflex,3)) return __LINE__;
    g_practice_owner=1;
    g_practice_userid=g_leader_userid[g_reflex]=g_owner;
    g_practice_reflex=g_reflex_userid;
    g_practice_round=g_round;
    if (!active_aim_drill() || practice_fire_allowed(g_reflex,3,10.0)) return __LINE__;
    g_practice_fire_life=5;
    g_practice_fire_until=12.0;
    if(!practice_fire_allowed(5,3,11.0) || consume_practice_trigger(5,11.0,12,11)) return __LINE__;
    g_owner=13;
    if(practice_fire_allowed(g_reflex,3,11.0) || consume_practice_trigger(g_reflex,11.0,12,11)) return __LINE__;
    g_owner=11;
    if (practice_fire_allowed(g_reflex,4,10.0) || practice_fire_allowed(g_reflex,3,12.0)) return __LINE__;
    if (consume_practice_trigger(g_reflex,11.0,12,12) || consume_practice_trigger(g_reflex,11.0,12,-1)) return __LINE__;
    if (!practice_fire_allowed(g_reflex,3,11.0) || !consume_practice_trigger(g_reflex,11.0,12,11)) return __LINE__;
    if (practice_fire_allowed(g_reflex,3,11.0) || consume_practice_trigger(g_reflex,11.0,12,11)) return __LINE__;
    g_practice_fire_until=20.0;
    g_player_life[g_reflex]++;
    if (practice_fire_allowed(g_reflex,3,11.0) || consume_practice_trigger(g_reflex,11.0,12,11)) return __LINE__;
    g_practice_auto_fire=true;
    g_practice_fast_turn=true;
    if (!practice_fire_allowed(g_reflex,3,11.0) || !practice_quick_turn(g_reflex,3) || practice_quick_turn(g_reflex,4)) return __LINE__;
    g_practice_target[3]=99;
    if (practice_fire_allowed(g_reflex,3,11.0) || practice_quick_turn(g_reflex,3)) return __LINE__;
    g_round++;
    if (active_aim_drill() || practice_quick_turn(g_reflex,3)) return __LINE__;
    if (g_hop_actor || practice_hop_ready(g_reflex,12.0,200.0,false)) return __LINE__;
    g_hop_actor=22;
    g_hop_owner=g_owner;
    g_hop_round=g_round;
    if(practice_hop_ready(5,12.0,200.0,false) || !practice_hop_ready(g_reflex,12.0,200.0,false)) return __LINE__;
    if (!practice_round() || practice_hop_ready(g_reflex,12.0,200.0,true) || practice_hop_ready(g_reflex,12.0,80.0,false)) return __LINE__;
    reset_actor_hop();
    if (g_hop_actor || g_hop_owner || g_hop_round!=g_round) return __LINE__;
    return 0;
}
