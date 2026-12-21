// One drill belongs to an engine-issued teammate ID. A request expires on
// respawn, owner change or round change. Other actors never consume it.
new g_practice_owner, g_practice_userid, g_practice_reflex, g_practice_target[33];
new bool:g_practice_pending;
new bool:g_practice_auto_fire, bool:g_practice_fast_turn;
new Float:g_practice_fire_until, g_practice_fire_life;
new g_hop_actor, g_hop_owner, g_hop_round=-1, Float:g_hop_ready;
new g_practice_round=-1;

// An open menu cannot authorize commands for the next drill or player.
enum PracticeMenu { menu_handle, menu_player, menu_teammate, menu_round, menu_revision };
new g_practice_revision, g_practice_menu[33][PracticeMenu];

bind_practice_menu(id,menu) {
    g_practice_menu[id][menu_handle]=menu;
    g_practice_menu[id][menu_player]=get_user_userid(id);
    g_practice_menu[id][menu_teammate]=g_reflex_userid;
    g_practice_menu[id][menu_round]=g_round;
    g_practice_menu[id][menu_revision]=g_practice_revision;
}

bool:consume_practice_menu(id,menu) {
    if(menu!=g_practice_menu[id][menu_handle]) return false;
    g_practice_menu[id][menu_handle]=-1;
    return g_practice_menu[id][menu_player]>0 && get_user_userid(id)==g_practice_menu[id][menu_player] &&
        g_reflex_userid==g_practice_menu[id][menu_teammate] && g_round==g_practice_menu[id][menu_round] &&
        g_practice_revision==g_practice_menu[id][menu_revision];
}

bool:practice_round() {
    // Keep diagnostic play out of the samples even after the operator stops the drill.
    return g_round==g_practice_round || (g_practice_owner>0 && !g_practice_pending) ||
        g_hop_actor>0 || g_round==g_hop_round;
}

bool:practice_owned_target(id) {
    return id>0 && id<sizeof(g_practice_target) && g_practice_target[id]>0 && is_user_connected(id) && is_user_bot(id) &&
        get_user_userid(id)==g_practice_target[id];
}

bool:active_aim_drill() {
    return g_practice_owner>0 && !g_practice_pending && g_reflex_userid>0 &&
        g_reflex_userid==g_practice_reflex && g_practice_round==g_round &&
        is_user_connected(g_practice_owner) && get_user_userid(g_practice_owner)==g_practice_userid;
}

bool:pending_practice_trigger(Float:now) {
    return active_aim_drill() && !g_practice_auto_fire && g_practice_fire_until>now &&
        g_practice_fire_life==g_player_life[g_reflex];
}

bool:practice_fire_allowed(actor,contact,Float:now) {
    if(actor!=g_reflex || !g_practice_owner || g_practice_pending) return true;
    return practice_owned_target(contact) && (g_practice_auto_fire ? active_aim_drill() : pending_practice_trigger(now));
}

bool:consume_practice_trigger(actor,Float:now,clipBefore,clipAfter) {
    if(actor!=g_reflex || clipAfter<0 || clipAfter>=clipBefore || !pending_practice_trigger(now)) return false;
    g_practice_fire_until=0.0;
    return true;
}

bool:practice_quick_turn(actor,contact) {
    return actor==g_reflex && g_practice_fast_turn && active_aim_drill() && practice_owned_target(contact);
}

reset_actor_hop() {
    if (g_hop_actor) g_hop_round=g_round;
    g_hop_owner=g_hop_actor=0;
    g_hop_ready=0.0;
}

bool:practice_hop_ready(actor,Float:now,Float:speed,bool:combat) {
    return g_hop_actor>0 && actor==g_reflex && g_hop_actor==g_reflex_userid &&
        g_hop_owner==g_leader_userid[actor] && g_hop_round==g_round && !combat &&
        !g_hold[actor] && speed>=130.0 && now>=g_hop_ready && now>=g_jump_until[actor] && !g_look_fixed[actor];
}
