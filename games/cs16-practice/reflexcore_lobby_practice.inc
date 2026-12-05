// Stationary target practice is confined to the owned local lobby. Retain the
// engine-issued user ID for every target. A later occupant of its slot is foreign.
#define PRACTICE_RING_TARGETS 7
new g_practice_owner, g_practice_userid, g_practice_reflex, g_practice_target[33];
new bool:g_practice_pending;
new bool:g_practice_auto_fire, bool:g_practice_fast_turn;
new Float:g_practice_fire_until, g_practice_fire_life;
new g_hop_actor, g_hop_owner, g_hop_round=-1, Float:g_hop_ready;
new g_practice_round=-1, g_practice_inventory_life=-1, g_practice_inventory[3];
new const PRACTICE_WEAPONS[]={CSW_HEGRENADE, CSW_FLASHBANG, CSW_SMOKEGRENADE};
new const PRACTICE_NAMES[][]={"weapon_hegrenade", "weapon_flashbang", "weapon_smokegrenade"};

bool:practice_round() {
    // Keep diagnostic play out of the samples even after the operator stops the drill.
    return g_round==g_practice_round || (g_practice_owner>0 && !g_practice_pending) ||
        g_hop_actor>0 || g_round==g_hop_round;
}

bool:lobby_operator(id) {
    if (!local_player(id) || spectator_client(id)) return false;
    if (g_leader_userid && get_user_userid(id)!=g_leader_userid) {
        client_print(id,print_chat,"[ReflexCore] This action belongs to the player who owns the teammate.");
        return false;
    }
    return true;
}

ensure_opponent(team) {
    if (get_playersnum(1)>=get_maxplayers()) return;
    for (new id=1; id<=get_maxplayers(); id++)
        if (is_user_connected(id) && _:cs_get_user_team(id)==team) return;
    server_cmd("yb add %d 0 %d 1 Lab-Opponent",get_cvar_num("yb_difficulty"),team);
}

add_opponent(id,CsTeams:team) {
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    if (get_playersnum(1)>=get_maxplayers()) {
        client_print(id,print_chat,"[ReflexCore] No free player slots.");
        return PLUGIN_HANDLED;
    }
    if (team==CS_TEAM_T) server_cmd("yb add_t");
    else server_cmd("yb add_ct");
    client_print(id,print_chat,"[ReflexCore] Requested a %s bot. Open H to check occupied slots.",
        team==CS_TEAM_T ? "T" : "CT");
    return PLUGIN_HANDLED;
}

bool:practice_owned_target(id) {
    return g_practice_target[id]>0 && is_user_connected(id) && is_user_bot(id) &&
        get_user_userid(id)==g_practice_target[id];
}

practice_targets() {
    new count=0;
    for (new id=1; id<=get_maxplayers(); id++)
        if (practice_owned_target(id) && is_user_alive(id)) count++;
    return count;
}

practice_menu_label(label[],size) {
    if (!g_practice_owner) copy(label,size,"Start aim practice (up to 7)");
    else if (g_practice_pending) copy(label,size,"Cancel practice (waiting for spawn)");
    else formatex(label,size,"Stop aim practice (%d targets)",practice_targets());
}

bool:active_aim_drill() {
    return g_practice_owner>0 && !g_practice_pending && g_reflex_userid==g_practice_reflex &&
        g_practice_round==g_round;
}

change_practice_control(id,item) {
    if (get_user_userid(id)!=g_practice_userid) {
        client_print(id,print_chat,"[ReflexCore] Start your aim practice first.");
    } else if (item==2) {
        g_practice_auto_fire=!g_practice_auto_fire;
        g_practice_fire_until=0.0;
    } else if (item==4) {
        g_practice_fast_turn=!g_practice_fast_turn;
        g_yaw_velocity=g_pitch_velocity=0.0;
    } else if (g_practice_auto_fire || !active_aim_drill() || !practice_targets()) {
        client_print(id,print_chat,"[ReflexCore] Single shots need live targets and Practice fire: Manual.");
    } else {
        g_practice_fire_until=get_gametime()+2.0;
        g_practice_fire_life=g_player_life[g_reflex];
        client_print(id,print_chat,"[ReflexCore] One eligible shot requested. Expires in two seconds.");
    }
    return bot_menu(id);
}

bool:practice_fire_allowed(contact,Float:now) {
    if (!active_aim_drill()) return true;
    return practice_owned_target(contact) && (g_practice_auto_fire ||
        (g_practice_fire_until>now && g_practice_fire_life==g_player_life[g_reflex]));
}

bool:consume_practice_trigger(Float:now,clipBefore,clipAfter) {
    if (!active_aim_drill() || g_practice_auto_fire || g_practice_fire_until<=now ||
        g_practice_fire_life!=g_player_life[g_reflex] || clipAfter<0 || clipAfter>=clipBefore) return false;
    g_practice_fire_until=0.0;
    return true;
}

report_practice_trigger() {
    if (g_practice_owner && is_user_connected(g_practice_owner) && get_user_userid(g_practice_owner)==g_practice_userid)
        client_print(g_practice_owner,print_chat,"[ReflexCore] Shot confirmed (magazine decreased).");
}

bool:practice_quick_turn(contact) {
    return g_practice_fast_turn && active_aim_drill() && practice_owned_target(contact);
}

reset_actor_hop() {
    if (g_hop_actor) g_hop_round=g_round;
    g_hop_owner=g_hop_actor=0;
    g_hop_ready=0.0;
}

toggle_actor_hop(id) {
    if (g_hop_actor) reset_actor_hop();
    else if (owned_reflex() && get_cvar_num("rc_lobby_studio")) {
        g_hop_actor=g_reflex_userid;
        g_hop_owner=get_user_userid(id);
        cancel_approach(lr_goal_changed);
        g_hop_round=g_round;
    } else client_print(id,print_chat,"[ReflexCore] Start your Studio teammate first.");
    return bot_menu(id);
}

bool:practice_hop(Float:now,Float:speed,bool:combat) {
    if (!g_hop_actor || g_hop_actor!=g_reflex_userid || combat || g_hold || speed<130.0 ||
        now<g_hop_ready || now<g_jump_until || g_look_fixed || !(pev(g_reflex,pev_flags)&FL_ONGROUND) ||
        pev(g_reflex,pev_waterlevel)>1 || pev(g_reflex,pev_movetype)!=MOVETYPE_WALK) return false;
    g_hop_ready=now+0.25;
    return true;
}

bool:near_practice_spawn(const Float:center[3],CsTeams:team) {
    new ent=0, Float:spawn[3];
    while ((ent=engfunc(EngFunc_FindEntityByString,ent,"classname",
        team==CS_TEAM_T ? "info_player_deathmatch" : "info_player_start"))>0) {
        pev(ent,pev_origin,spawn);
        if (get_distance_f(center,spawn)<=320.0) return true;
    }
    return false;
}

bool:practice_position(const Float:center[3],index,Float:position[3],trace) {
    new Float:angle=360.0*float(index)/float(PRACTICE_RING_TARGETS);
    new Float:top[3],Float:bottom[3],Float:fraction,Float:normal[3];
    top[0]=center[0]+128.0*floatcos(angle,degrees);
    top[1]=center[1]+128.0*floatsin(angle,degrees);
    top[2]=center[2]+28.0;
    copy_point(bottom,top);
    bottom[2]-=64.0;
    engfunc(EngFunc_TraceHull,top,bottom,DONT_IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    get_tr2(trace,TR_flFraction,fraction);
    get_tr2(trace,TR_vecPlaneNormal,normal);
    if (get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid) || fraction>=1.0 ||
        normal[2]<0.7 || get_tr2(trace,TR_pHit)>0) return false;
    get_tr2(trace,TR_vecEndPos,position);
    position[2]+=1.0;
    engfunc(EngFunc_TraceHull,center,position,DONT_IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    get_tr2(trace,TR_flFraction,fraction);
    return !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid) && fraction>=1.0;
}

bool:studio_practice_supplies() {
    return get_cvar_num("rc_lobby_studio") != 0 && get_cvar_num("rc_lobby_supplies") != 0;
}

fill_lobby_grenades(id) {
    for (new k=0;k<sizeof(PRACTICE_WEAPONS);k++) {
        new weapon=PRACTICE_WEAPONS[k];
        if (!user_has_weapon(id,weapon) && give_item(id,PRACTICE_NAMES[k])<=0) continue;
        new limit=weapon==CSW_FLASHBANG ? 2 : 1;
        if (cs_get_user_bpammo(id,weapon)<limit) cs_set_user_bpammo(id,weapon,limit);
    }
}

refill_practice_grenades(id) {
    if (!is_user_alive(id) || studio_practice_supplies()) return;
    if (g_practice_inventory_life!=g_player_life[id]) {
        for (new k=0;k<sizeof(PRACTICE_WEAPONS);k++) {
            new weapon=PRACTICE_WEAPONS[k];
            g_practice_inventory[k]=user_has_weapon(id,weapon) ? cs_get_user_bpammo(id,weapon) : 0;
        }
    }
    g_practice_inventory_life=g_player_life[id];
    fill_lobby_grenades(id);
}

restore_practice_inventory(id,userid) {
    if (!is_user_alive(id) || get_user_userid(id)!=userid || g_practice_inventory_life!=g_player_life[id]) return;
    for (new k=0;k<sizeof(PRACTICE_WEAPONS);k++) {
        new weapon=PRACTICE_WEAPONS[k];
        if (!user_has_weapon(id,weapon)) continue;
        if (!g_practice_inventory[k]) {
            new ent=0;
            while ((ent=engfunc(EngFunc_FindEntityByString,ent,"classname",PRACTICE_NAMES[k]))>0) {
                if (pev(ent,pev_owner)!=id) continue;
                if (ent==get_ent_data_entity(id,"CBasePlayer","m_pActiveItem")) engclient_cmd(id,"weapon_knife");
                if (ExecuteHamB(Ham_RemovePlayerItem,id,ent)) ExecuteHamB(Ham_Item_Kill,ent);
                break;
            }
        }
        cs_set_user_bpammo(id,weapon,min(cs_get_user_bpammo(id,weapon),g_practice_inventory[k]));
    }
}

stop_aim_practice() {
    if (!g_practice_owner) return;
    new owner=g_practice_owner,userid=g_practice_userid;
    g_practice_owner=g_practice_userid=g_practice_reflex=0;
    g_practice_pending=false;
    g_practice_auto_fire=g_practice_fast_turn=false;
    g_practice_fire_until=0.0;
    g_yaw_velocity=g_pitch_velocity=0.0;
    restore_practice_inventory(owner,userid);
    g_practice_inventory_life=-1;
    for (new id=1;id<=get_maxplayers();id++) {
        if (practice_owned_target(id)) server_cmd("kick #%d",g_practice_target[id]);
        g_practice_target[id]=0;
    }
    server_exec();
}

start_aim_practice(const Float:center[3],CsTeams:team) {
    new trace=create_tr2(),opposite=3-_:team;
    cancel_approach(lr_goal_changed);
    g_practice_round=g_round;
    g_practice_pending=false;
    for (new i=0;i<PRACTICE_RING_TARGETS && get_playersnum(1)<get_maxplayers();i++) {
        new Float:point[3];
        if (!practice_position(center,i,point,trace)) continue;
        new name[24];
        formatex(name,charsmax(name),"Reflex Target %d",i+1);
        new bot=create_lobby_player(name,opposite);
        if (!bot) continue;
        g_practice_target[bot]=get_user_userid(bot);
        if (!is_user_alive(bot)) ExecuteHamB(Ham_CS_RoundRespawn,bot);
        if (!is_user_alive(bot)) {
            server_cmd("kick #%d",g_practice_target[bot]);
            g_practice_target[bot]=0;
            continue;
        }
        // Check occupancy after the engine has actually spawned a player.
        engfunc(EngFunc_TraceHull,point,point,DONT_IGNORE_MONSTERS,HULL_HUMAN,bot,trace);
        if (get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid)) {
            server_cmd("kick #%d",g_practice_target[bot]);
            g_practice_target[bot]=0;
            continue;
        }
        engfunc(EngFunc_SetOrigin,bot,point);
        set_pev(bot,pev_velocity,Float:{0.0,0.0,0.0});
    }
    free_tr2(trace);
    new alive=practice_targets();
    client_print(g_practice_owner,print_chat,"[ReflexCore] Aim practice placed %d/7 targets. %d free slots.",
        alive,get_maxplayers()-get_playersnum(1));
    if (!alive) stop_aim_practice();
}

service_aim_practice() {
    if (!g_practice_owner) return;
    if ((!g_practice_pending && g_round!=g_practice_round) ||
        !local_player(g_practice_owner) || spectator_client(g_practice_owner) ||
        get_user_userid(g_practice_owner)!=g_practice_userid || !owned_reflex() || g_reflex_userid!=g_practice_reflex) {
        stop_aim_practice();
        return;
    }
    if (g_practice_pending) {
        if (!is_user_alive(g_reflex)) return;
        new Float:center[3],CsTeams:team=cs_get_user_team(g_reflex);
        pev(g_reflex,pev_origin,center);
        if ((team==CS_TEAM_T || team==CS_TEAM_CT) && near_practice_spawn(center,team))
            start_aim_practice(center,team);
    }
    if (g_practice_owner && g_practice_fire_until>0.0 && get_gametime()>=g_practice_fire_until) {
        g_practice_fire_until=0.0;
        client_print(g_practice_owner,print_chat,"[ReflexCore] Shot request expired. No discharge confirmed.");
    }
    if (g_practice_owner && !g_practice_pending) refill_practice_grenades(g_practice_owner);
}

set_aim_practice(id,bool:enable,bool:from_bot_menu=false) {
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    if (!enable) {
        if (get_user_userid(id)==g_practice_userid) stop_aim_practice();
        return from_bot_menu ? bot_menu(id) : show_lobby(id);
    }
    if (g_practice_owner) return from_bot_menu ? bot_menu(id) : show_lobby(id);
    if (!get_cvar_num("rc_lobby_studio") || !owned_reflex() ||
        get_user_userid(id)!=g_leader_userid || get_playersnum(1)>=get_maxplayers()) {
        client_print(id,print_chat,"[ReflexCore] Practice needs your Studio teammate and at least one free slot.");
        return PLUGIN_HANDLED;
    }
    g_practice_owner=id;
    g_practice_userid=get_user_userid(id);
    g_practice_reflex=g_reflex_userid;
    g_practice_pending=true;
    service_aim_practice();
    if (g_practice_pending)
        client_print(id,print_chat,"[ReflexCore] Armed. Targets appear when Reflex returns to a team spawn. Cancel with H.");
    return from_bot_menu ? bot_menu(id) : show_lobby(id);
}
