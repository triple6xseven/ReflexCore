#include <amxmodx>
#include <cstrike>
#include <fun>
#include <hamsandwich>
#define PLAYER_LIMIT 32
#include "reflexcore_lobby_view.inc"
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    new bool:g_owner_bots_enabled, bool:g_owner_removing[PLAYER_LIMIT+1];
#endif
#include "reflexcore_lobby_actor.inc"
#include "reflexcore_lobby_pilot.inc"
#include "reflexcore_lobby_practice.inc"

new g_ammo[33], g_bhop[33];
new g_watch[33], g_watch_life[33];
#include "reflexcore_lobby_dev_spectator.inc"
new Float:g_lastChange;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    #include "reflexcore_owner_bots.inc"
#endif
public plugin_init()
{
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    register_plugin("ReflexCore Owner Bots", LOBBY_VERSION, "ReflexCore");
    if(!is_dedicated_server()) return;
    register_srvcmd("rc_reflex_owner_bots","manage_owner_bots");
    load_navigation();
    register_actor_senses();
    register_event("HLTV","actor_new_round","a","1=0","2=0");
    register_logevent("actor_live_round",2,"1=Round_Start");
    register_logevent("owner_bots_round_end",2,"1=Round_End");
    register_logevent("actor_bomb_drop",3,"2=Dropped_The_Bomb");
    register_logevent("actor_bomb_pickup",3,"2=Got_The_Bomb");
    register_forward(FM_StartFrame,"lobby_tick");
    RegisterHam(Ham_Spawn,"player","lobby_spawn",1);
    RegisterHam(Ham_Killed,"player","actor_death",1);
    RegisterHam(Ham_TraceAttack,"player","actor_hit",1);
    RegisterHam(Ham_TakeDamage,"player","actor_under_fire",1);
#else
    register_plugin("ReflexCore Local Lobby", LOBBY_VERSION, "ReflexCore");
    actor_reason(0,"follow","waiting_for_actor");
    copy(g_last[0],charsmax(g_last[]),"none");
    copy(g_camera_intent[0],charsmax(g_camera_intent[]),"idle");
    register_clcmd("rc_lobby", "show_lobby");
    // Older open clients still have rc_lobby_enable bound to F9.
    register_clcmd("rc_lobby_enable", "toggle_pilot");
    register_clcmd("rc_pilot", "toggle_pilot");
    register_srvcmd("rc_pilot_stop", "stop_host_pilot");
    register_cvar("rc_lobby_listen", "0");
    register_forward(FM_CmdStart, "pilot_command");
    register_forward(FM_CmdEnd, "pilot_command_end", 1);
    g_pilot_stamp=register_cvar("rc_pilot_move_stamp","0",FCVAR_SPONLY|FCVAR_UNLOGGED);
    g_pilot_api=register_cvar("rc_pilot_move_api","0",FCVAR_SPONLY|FCVAR_UNLOGGED);
    g_pilot_ack=register_cvar("rc_pilot_move_ack","0",FCVAR_SPONLY|FCVAR_UNLOGGED);
    set_pcvar_num(g_pilot_stamp,0);
    set_pcvar_num(g_pilot_api,0);
    set_pcvar_num(g_pilot_ack,0);
    register_cvar("rc_lobby_studio","0");
    register_cvar("rc_lobby_supplies","0");
    register_clcmd("rc_lobby_bhop", "toggle_bhop");
    register_forward(FM_PlayerPreThink, "held_jump");
    register_clcmd("rc_bot_menu","bot_menu");
    set_task(1.0, "refill_wallets", 0, "", 0, "b");
    register_clcmd("rc_lobby_clear", "clear_bots");
    register_clcmd("rc_lobby_ct", "add_ct");
    register_clcmd("rc_lobby_t", "add_t");
    register_clcmd("rc_lobby_fly", "toggle_fly");
    register_clcmd("rc_lobby_restart", "restart_round");
    register_clcmd("rc_lobby_cheats","allow_cheats");
    register_clcmd("rc_lobby_ammo", "toggle_ammo");
    register_clcmd("rc_lobby_balance", "no_balance");
    register_clcmd("rc_lobby_limits", "no_limits");
    register_clcmd("rc_lobby_long", "long_round");
    register_cvar("rc_lobby_host","");
    configure_listen_pilot();
    if(is_dedicated_server()) load_navigation();
    else if(pilot_map_ready()) load_navigation(g_listen_root);
    register_actor_senses();
    learning_setup();
    register_event("HLTV","actor_new_round","a","1=0","2=0");
    register_logevent("actor_live_round",2,"1=Round_Start");
    register_logevent("actor_bomb_drop",3,"2=Dropped_The_Bomb");
    register_logevent("actor_bomb_pickup",3,"2=Got_The_Bomb");
    set_task(0.5,"lobby_state",0,"",0,"b");
    set_task(0.3, "update_watchers", 0, "", 0, "b");
    register_cvar("rc_lobby_probe_client","0");
    register_message(get_user_msgid("MOTD"),"lobby_probe_motd");
    register_srvcmd("rc_lobby_probe","probe_lobby");
    register_forward(FM_StartFrame,"lobby_tick");
    RegisterHam(Ham_Spawn,"player","lobby_spawn",1);
    RegisterHam(Ham_Killed,"player","actor_death",1);
    RegisterHam(Ham_TraceAttack,"player","actor_hit",1);
    RegisterHam(Ham_TakeDamage,"player","actor_under_fire",1);
    RegisterHam(Ham_TakeDamage,"player","episode_damage_pre");
    RegisterHam(Ham_TakeDamage,"player","episode_damage_post",1);
    register_logevent("lobby_round_end",2,"1=Round_End");
    register_event("TeamInfo","team_changed","a");
    register_event("CurWeapon", "supply_ammo", "be", "1=1");
#endif
}

bool:lobby_is_local()
{
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    return false;
#else
    if (!is_dedicated_server() || !get_cvar_num("sv_lan"))
        return false;
    new bindip[32];
    get_cvar_string("ip", bindip, charsmax(bindip));
    new host[32];
    get_cvar_string("rc_lobby_host", host, charsmax(host));
    return equal(bindip, "127.0.0.1") || (host[0] && (equal(bindip, host) || equal(bindip, "0.0.0.0")));
#endif
}

bool:local_player(id)
{
    if (id < 1 || id > get_maxplayers() || !is_user_connected(id) || is_user_bot(id) || !lobby_is_local())
        return false;
    new ip[32];
    get_user_ip(id, ip, charsmax(ip), 1);
    new host[32];
    get_cvar_string("rc_lobby_host", host, charsmax(host));
    return equal(ip, "127.0.0.1") || (host[0] && equal(ip, host));
}

bool:spectator_client(id)
{
    new spectator[8];
    get_user_info(id,"_rcspec",spectator,charsmax(spectator));
    return bool:equal(spectator,"1");
}

public show_lobby(id)
{
    if (!local_player(id)) return PLUGIN_HANDLED;
    new title[120], occupied=get_playersnum(1);
    formatex(title,charsmax(title),"ReflexCore | Aim profile: %s^nSlots: %d/%d (%d free)",
        g_precision[g_reflex] ? "Precision" : "Normal",occupied,get_maxplayers(),get_maxplayers()-occupied);
    new menu = menu_create(title, "choose");
    menu_additem(menu,g_precision[g_reflex] ? "Aim profile: Normal" : "Aim profile: Normal (active)","12");
    menu_additem(menu,g_precision[g_reflex] ? "Aim profile: Precision (active)" : "Aim profile: Precision","13");
    menu_additem(menu,"Follow me","5");
    menu_additem(menu,"Play Objective","8");
    menu_additem(menu,"Hold / Cover","6");
    menu_additem(menu,"Spectate ReflexCore / stop watching","9");
    menu_additem(menu,"Play on my team","0");
    menu_additem(menu,"Play against me","1");
    menu_additem(menu,"Add T bot","14");
    menu_additem(menu,"Add CT bot","2");
    add_practice_item(menu);
    menu_additem(menu,"Bot settings (J)","10");
    menu_additem(menu,"Restart round","4");
    menu_additem(menu,"Regroup","11");
    menu_display(id, menu);
    return PLUGIN_HANDLED;
}

public choose(id, menu, item)
{
    new info[8], access, callback, name[64];
    if (item >= 0) {
        menu_item_getinfo(menu,item,access,info,charsmax(info),name,charsmax(name),callback);
        item=str_to_num(info);
    }
    menu_destroy(menu);
    if (item == MENU_EXIT || !local_player(id)) return PLUGIN_HANDLED;
    if (item == 10) return bot_menu(id);
    if (item == 14) return add_t(id);
    if (item == 15 || item == 16) return set_aim_practice(id,item == 15);
    if (item == 2) return add_ct(id);
    if (item == 3) return clear_bots(id);
    if (item == 4) return restart_round(id);
    if (item == 9) {
        if (g_watch[id]) {
            release_watch_target(id);
            g_watch[id]=0;
            g_dev_spectator_port[id]=0;
            return PLUGIN_HANDLED;
        }
        if (!owned_reflex()) {
            client_print(id,print_chat,"[ReflexCore] Add a teammate before watching.");
            return PLUGIN_HANDLED;
        }
        if (cs_get_user_team(id)!=CS_TEAM_SPECTATOR) engclient_cmd(id,"jointeam","6");
        if (cs_get_user_team(id)==CS_TEAM_SPECTATOR) {
            g_watch[id]=g_reflex_userid;
            g_watch_life[id]=-1;
            update_watchers();
        } else client_print(id,print_chat,"[ReflexCore] Choose Spectator first, then open H again.");
        return PLUGIN_HANDLED;
    }
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    if (item == 8) {
        if (!owned_reflex() || !g_nav_count) {client_print(id,print_chat,"[ReflexCore] Waiting for the actor and map route.");return PLUGIN_HANDLED;}
        actor_order(g_reflex,"objective");
        client_print(id,print_chat,"[ReflexCore] Playing the current objective.");
        return PLUGIN_HANDLED;
    }
    if (item == 12 || item == 13) {
        actor_order(g_reflex,item == 13 ? "precision" : "normal");
        client_print(id,print_chat,"[ReflexCore] Aim profile: %s",g_precision[g_reflex] ? "Precision" : "Normal");
        return show_lobby(id);
    }
    new CsTeams:team = cs_get_user_team(id);
    if (team != CS_TEAM_T && team != CS_TEAM_CT) {
        client_print(id, print_chat, "[ReflexCore] Join T or CT first.");
        return PLUGIN_HANDLED;
    }
    if (get_gametime() < g_lastChange + 2.0) return PLUGIN_HANDLED;
    if (item == 5 || item == 6 || item == 11) {
        if (!owned_reflex() || cs_get_user_team(g_reflex) != team) {
            client_print(id, print_chat, "[ReflexCore] Put ReflexCore on your team first.");
            return PLUGIN_HANDLED;
        }
        g_leader_userid[g_reflex]=get_user_userid(id);
        actor_order(g_reflex,item==6 ? "hold" : (item==11 ? "regroup" : "follow"));
        client_print(id,print_chat,g_hold[g_reflex] ? "[ReflexCore] Holding position." : "[ReflexCore] Regrouping to your reachable position.");
        return PLUGIN_HANDLED;
    }
    g_hold[g_reflex] = false;
    g_roam[g_reflex] = false;
    g_manual_follow[g_reflex] = false;
    reset_reflex_route(g_reflex);
    g_lastChange = get_gametime();
    new ally = _:team, enemy = 3 - ally;
    stop_aim_practice();
    new side=item==0 ? ally : enemy;
    if(owned_reflex()){
        g_leader_userid[g_reflex]=get_user_userid(id);
        if(_:cs_get_user_team(g_reflex)!=side){
            reset_actor_life(g_reflex);
            cs_set_user_team(g_reflex,CsTeams:side);
            ExecuteHamB(Ham_CS_RoundRespawn,g_reflex);
        }
    }else if (!join_reflex(side, get_user_userid(id))) {
        client_print(id, print_chat, "[ReflexCore] Could not join the selected team.");
        return PLUGIN_HANDLED;
    }
    if(owned_reflex() && _:cs_get_user_team(g_reflex)==side) server_print("Lobby menu verified Reflex side %d",side);
    if (item == 0) ensure_opponent(enemy);
    return PLUGIN_HANDLED;
}

public clear_bots(id) {
    if (lobby_operator(id)) {
        stop_aim_practice();
        remove_reflex();
        server_cmd("yb kickall instant");
    }
    return PLUGIN_HANDLED;
}
public add_ct(id) { return add_opponent(id, CS_TEAM_CT); }
public add_t(id) { return add_opponent(id, CS_TEAM_T); }
public restart_round(id) { if (lobby_operator(id)) server_cmd("sv_restart 1"); return PLUGIN_HANDLED; }
public no_balance(id) { if (lobby_operator(id)) set_cvar_num("mp_autoteambalance", 0); return PLUGIN_HANDLED; }
public no_limits(id) { if (lobby_operator(id)) set_cvar_num("mp_limitteams", 0); return PLUGIN_HANDLED; }
public allow_cheats(id) { if(lobby_operator(id)) set_cvar_num("sv_cheats",1); return PLUGIN_HANDLED; }
public long_round(id) { if (lobby_operator(id)) set_cvar_float("mp_roundtime", 9.0); return PLUGIN_HANDLED; }
public toggle_fly(id) { if (local_player(id) && is_user_alive(id)) set_user_noclip(id, !get_user_noclip(id)); return PLUGIN_HANDLED; }
public toggle_ammo(id) {
    if (local_player(id)) {
        g_ammo[id] = !g_ammo[id];
        client_print(id, print_chat, "[ReflexCore] Reserve refill: %s", g_ammo[id] ? "on" : "off");
        supply_ammo(id);
    }
    return PLUGIN_HANDLED;
}
public refill_wallets() {
    service_aim_practice();
    if (!lobby_is_local()) return;
    new bool:supplies=studio_practice_supplies();
    if (supplies && owned_reflex() && is_user_alive(g_reflex)) fill_lobby_grenades(g_reflex);
    for (new id = 1; id <= get_maxplayers(); id++) {
        if (!local_player(id)) continue;
        if (supplies && !spectator_client(id) && is_user_alive(id) && get_user_userid(id)==g_leader_userid[g_reflex])
            fill_lobby_grenades(id);
        new addr[32], host[24], port[8], path[80];
        get_user_ip(id, addr, charsmax(addr));
        strtok(addr, host, charsmax(host), port, charsmax(port), ':');
        formatex(path, charsmax(path), "addons/reflex-lobby/client-%d.live", str_to_num(port));
        new file = fopen(path, "wt");
        if (file) {
            fputs(file, "local-client");
            fclose(file);
        }

    }
    for (new id = 1; id <= get_maxplayers(); id++)
        if (is_user_alive(id) && cs_get_user_money(id) < 16000)
            cs_set_user_money(id, 16000, 0);
}
public toggle_bhop(id) {
    if (local_player(id)) {
        g_bhop[id] = !g_bhop[id];
        client_print(id, print_chat, "[ReflexCore] Hold Space to hop: %s", g_bhop[id] ? "on" : "off");
    }
    return PLUGIN_HANDLED;
}
public held_jump(id) {
    if (g_bhop[id] && is_user_alive(id) && (pev(id, pev_button) & IN_JUMP)
        && (pev(id, pev_flags) & FL_ONGROUND) && pev(id, pev_waterlevel) < 2)
        set_pev(id, pev_oldbuttons, pev(id, pev_oldbuttons) & ~IN_JUMP);
}
public client_putinserver(id) {
    if (g_pilot_id == id) release_pilot("client_changed", false);
    g_watch[id]=0;
    g_watch_life[id]=-1;
    g_bhop[id] = 0;
    g_ammo[id] = 0;
    g_dev_spectator_port[id]=0;
    if(local_player(id)) {
        server_print("Lobby local human connected");
        new address[32];
        get_user_ip(id,address,charsmax(address),0);
        new probe_mode=get_cvar_num("rc_lobby_probe_client");
        if(probe_mode!=0 && equal(address,"127.0.0.1:27165")){
            new data[1]; data[0]=get_user_userid(id);
            set_task(1.5,"probe_team",10000+id,data,1);
        }else if(probe_mode==2 && equal(address,"127.0.0.1:27166")){
            new data[1]; data[0]=get_user_userid(id);
            set_task(1.5,"probe_spectate",12000+id,data,1);
        }
    }
}
public client_disconnected(id) {
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    owner_bots_observe_disconnect(id);
    if(g_owner_active[id]>0 && get_user_userid(id)==g_owner_active[id] &&
        (!pev_valid(id) || pev_serial(id)==g_owner_active_serial[id])){
        retire_cue_owner(id,g_owner_active[id]);
        retire_actor_route(id,g_owner_active[id],g_player_life[id]);
        g_owner_active[id]=g_owner_active_serial[id]=0;
    }
#else
    if(id==g_reflex){
        retire_cue_owner(id,g_reflex_userid);
        retire_actor_route(id,g_reflex_userid,g_player_life[id]);
    }
    if (g_practice_owner == id || id == g_reflex) stop_aim_practice();
    g_practice_target[id]=0;
    g_watch[id]=0;
    g_dev_spectator_port[id]=0;
    remove_task(13000+id);
    if (get_user_userid(id) == g_leader_userid[g_reflex]) g_leader_userid[g_reflex]=0;
    if (g_pilot_id == id) release_pilot("disconnected", false);
#endif
}
public team_changed(){
    new id=read_data(1);
    if (g_pilot_id == id) {
        new teamName[16];
        read_data(2,teamName,charsmax(teamName));
        if (!equal(teamName,g_pilot_team == CS_TEAM_CT ? "CT" : "TERRORIST"))
            release_pilot("team_changed");
    }
    if(!local_player(id) || spectator_client(id) || owned_reflex()) return;
    new team[16];
    read_data(2,team,charsmax(team));
    if(!equal(team,"CT") && !equal(team,"TERRORIST")) return;
    new data[1]; data[0]=get_user_userid(id);
    if(!task_exists(9000+id)) set_task(0.5,"add_teammate",9000+id,data,1);
}
public add_teammate(data[], task){
    new id=task-9000;
    if(!local_player(id) || spectator_client(id) || get_user_userid(id)!=data[0] || owned_reflex()) return;
    new CsTeams:team=cs_get_user_team(id);
    if(team!=CS_TEAM_CT && team!=CS_TEAM_T) return;
    spawn_teammate(team,data[0]);
}

bool:spawn_teammate(CsTeams:team,userid){
    if (!join_reflex(_:team,userid)) return false;
    ensure_opponent(3-_:team);
    return true;
}
public supply_ammo(id) {
    if (!g_ammo[id] || !local_player(id) || !is_user_alive(id)) return;
    new w = get_user_weapon(id);
    if (w > 0 && w < 31 && !((1<<w) & ((1<<CSW_KNIFE)|(1<<CSW_C4)|(1<<CSW_HEGRENADE)|(1<<CSW_FLASHBANG)|(1<<CSW_SMOKEGRENADE))))
        cs_set_user_bpammo(id, w, 90);
}

public probe_lobby() {
    if (!lobby_is_local()) return PLUGIN_HANDLED;
    g_probe=true;
    if (!owned_reflex()) join_reflex(1, 0);
    g_roam[g_reflex]=true;
    server_cmd("yb add 2 0 2 1 Probe-CT");
    return PLUGIN_HANDLED;
}

public lobby_spawn(id) {
    if(!is_user_alive(id)) return;
    if (g_pilot_id == id) release_pilot("respawn");
    g_player_life[id]++;
    if(owned_actor(id)) reset_actor_life(id);
}
public lobby_round_end(){
    if (g_practice_owner && !g_practice_pending) stop_aim_practice();
    if (g_pilot_id) release_pilot("round_ended");
    cancel_approach(lr_goal_changed);
    g_frozen=true;
    if(owned_reflex()) server_print("Lobby life: patrol_cells_entered=%d visible_enemy_ticks=%d attack_clip_decrements=%d",g_cell_transitions[g_reflex],g_visible_samples[g_reflex],g_clip_decrements[g_reflex]);
    if(g_probe && owned_reflex()) server_print("Lobby fire gates: contact_ticks=%d lost_contact=%d ready_ticks=%d aim_refused=%d attack_requests=%d enemy_hit_traces=%d",
        g_probe_contact_ticks[g_reflex],g_probe_lost_contact[g_reflex],g_probe_ready_ticks[g_reflex],g_probe_aim_refused[g_reflex],g_probe_fire_requests[g_reflex],g_probe_hits[g_reflex]);
}

actor_order(actor,const order[]){
    if(equal(order,"precision") || equal(order,"normal")){
        new bool:precision=bool:equal(order,"precision");
        if(g_precision[actor]==precision) return;
        g_precision[actor]=precision;
        g_yaw_velocity[actor]=g_pitch_velocity[actor]=0.0;
        g_precision_lost_at[actor]=0.0;
        g_burst[actor]=0;
        g_shot_at[actor]=floatmax(g_shot_at[actor],get_gametime()+0.04);
        g_scan_until[actor]=0.0;
    }else{
        if(actor==g_reflex) cancel_approach(lr_goal_changed);
        g_hold[actor]=bool:equal(order,"hold");
        g_roam[actor]=bool:equal(order,"objective");
        g_manual_follow[actor]=bool:(equal(order,"follow") || equal(order,"regroup"));
        g_following[actor]=bool:equal(order,"regroup");
        if(owned_actor(actor)) reset_site_objective(actor,actor_userid(actor),g_player_life[actor]);
        reset_reflex_route(actor);
    }
    g_move_speed[actor]=0.0;
    refresh_reflex_perception_and_tactics(actor);
}

public lobby_state(){
    if (g_pilot_id) check_pilot_scope();
    if (!is_dedicated_server() && get_cvar_num("rc_lobby_listen")) {
        write_listen_pilot_status();
    }
    if(!lobby_is_local()) return;
    new path[]="addons/reflex-lobby/order.txt", line[32];
    new length=file_size(path);
    if(length>0 && length<sizeof(line)){
        new order=fopen(path,"rt");
        if(order){
            fgets(order,line,charsmax(line));fclose(order);
            if(delete_file(path)){
                trim(line);
                if(equal(line,"hold")||equal(line,"follow")||equal(line,"regroup")||
                   equal(line,"objective")||equal(line,"normal")||equal(line,"precision")) actor_order(g_reflex,line);
            }
        }
    }
    new mode=learning_mode();
    new status=fopen("addons/reflex-lobby/status.txt","wt");
    if(!status) return;
    new CsTeams:team=owned_reflex() ? cs_get_user_team(g_reflex) : CS_TEAM_UNASSIGNED;
    new bomb[14];
    copy(bomb,charsmax(bomb),g_bomb);
    if(!g_plant_observed && owned_reflex() && user_has_weapon(g_reflex,CSW_C4)) copy(bomb,charsmax(bomb),"carried");
    fprintf(status,"schema=reflexcore.cs16.actor.v1^nversion=%s^ngoal=%s^naim=%s^nreason=%s^nteam=%s^nround=%d^nlife=%d^nbomb=%s^nlast=%s^nlearning_samples=%d^n",
        LOBBY_VERSION,g_goal[g_reflex],g_precision[g_reflex] ? "precision" : "normal",g_reason[g_reflex],team==CS_TEAM_T ? "t" : (team==CS_TEAM_CT ? "ct" : "none"),
        g_round,g_reflex ? g_player_life[g_reflex] : 0,bomb,g_last[g_reflex],g_lr_seq);
    if(g_lr_session[0]) fprintf(status,"actor_session=%s^n",g_lr_session);
    write_pilot_fields(status);
    write_dev_spectator(status);
    fprintf(status,"practice=%s^npractice_targets=%d^n",g_practice_owner ?
        (g_practice_pending ? "armed" : "active") : (practice_round() ? "finished" : "off"),
        g_practice_owner ? practice_targets() : 0);
    write_actor_observations(g_reflex,status);
    new scope[ActorCueScope],Float:contact_at;
    actor_cue_scope(g_reflex,scope,team);
    if(cue_scope_matches(scope)) contact_at=g_actor_contact[g_reflex][contact_acquired_at];
    fprintf(status,"camera=%s^nmove_start_ms=%d^nshot_ms=%d^ndamage_reaction_ms=%d^n",
        g_camera_intent[g_reflex],g_first_move[g_reflex]>0.0 && g_round_ready>0.0 ? floatround((g_first_move[g_reflex]-g_round_ready)*1000.0) : -1,
        g_first_discharge[g_reflex]>0.0 && contact_at>0.0 ? floatround((g_first_discharge[g_reflex]-contact_at)*1000.0) : -1,
        g_damage_at[g_reflex]>0.0 && contact_at>=g_damage_at[g_reflex] && contact_at-g_damage_at[g_reflex]<=1.5 ?
            floatround((contact_at-g_damage_at[g_reflex])*1000.0) : -1);
    fprintf(status,"learning_mode=%s^nlearning_policy=%s^nlearning_experience=%s^n",
        mode==LEARN_ADAPT ? "learn" : (mode==LEARN_OBSERVE ? "observe" : "off"),g_lr_behavior,g_lr_cost_id);
    if(g_lr_map[0]) fprintf(status,"learning_session=%s^nlearning_request=%s^n",g_lr_session,g_lr_request);
    fprintf(status,"learning_admitted=%d^nlearning_finished=%d^nlearning_direct=%d^nlearning_reached=%d^nlearning_contact=%d^nlearning_horizon=%d^n",
        g_lr_counts[lr_admitted],g_lr_counts[lr_finished],g_lr_counts[lr_direct],g_lr_counts[lr_reached],
        g_lr_counts[lr_contact],g_lr_counts[lr_horizon]);
    fprintf(status,"learning_replanned=%d^nlearning_goal_changed=%d^nlearning_life_ended=%d^nlearning_mode_disabled=%d^n",
        g_lr_counts[lr_replanned],g_lr_counts[lr_goal_changed],g_lr_counts[lr_life_ended],g_lr_counts[lr_mode_disabled]);
    fprintf(status,"learning_ineligible=%d^nlearning_no_route=%d^nlearning_no_alternative=%d^nlearning_cooldown=%d^nlearning_invalid=%d^nlearning_io_error=%d^nlearning_memory_rejected=%d^n",
        g_lr_counts[lr_ineligible],g_lr_counts[lr_no_route],g_lr_counts[lr_no_alternative],g_lr_counts[lr_cooldown],
        g_lr_counts[lr_invalid],g_lr_counts[lr_io_error],g_lr_memory_rejected);
    fclose(status);
}

release_watch_target(id) {
    if (g_watch_life[id]<0 || !owned_reflex() || g_reflex_userid!=g_watch[id] ||
        pev(id,pev_iuser2)!=g_reflex) return;
    set_ent_data_entity(id,"CBasePlayer","m_hObserverTarget",-1);
    set_pev(id,pev_iuser1,OBS_ROAMING);
    set_pev(id,pev_iuser2,0);
}

public update_watchers() {
    accept_dev_spectator();
    for (new id=1;id<=get_maxplayers();id++) {
        if (g_dev_spectator_port[id] && local_player(id) && cs_get_user_team(id)==CS_TEAM_SPECTATOR &&
            owned_reflex() && g_watch[id]!=g_reflex_userid) {
            g_watch[id]=g_reflex_userid;
            g_watch_life[id]=-1;
        }
        if (!g_watch[id]) continue;
        if (!local_player(id) || cs_get_user_team(id)!=CS_TEAM_SPECTATOR ||
            !owned_reflex() || g_watch[id]!=g_reflex_userid) {g_watch[id]=0;continue;}
        if (!is_user_alive(g_reflex)) {
            release_watch_target(id);
            g_watch_life[id]=-1;
            continue;
        }
        if (g_watch_life[id] == g_player_life[g_reflex]) continue;
        g_watch_life[id]=g_player_life[g_reflex];
        set_ent_data_entity(id,"CBasePlayer","m_hObserverTarget",g_reflex);
        set_pev(id,pev_iuser1,OBS_IN_EYE);
        set_pev(id,pev_iuser2,g_reflex);
    }
}

public probe_team(data[],task){
    // This probe only acts on the tagged test client.
    new id=task-10000;
    if(!local_player(id) || get_user_userid(id)!=data[0]) return;
    engclient_cmd(id,"jointeam","2"); engclient_cmd(id,"joinclass","1");
    set_task(13.0,"probe_menu",11000+id,data,1);
}

public probe_spectate(data[],task){
    new id=task-12000;
    if(get_cvar_num("rc_lobby_probe_client")!=2 || !local_player(id) || get_user_userid(id)!=data[0]) return;
    engclient_cmd(id,"jointeam","6");
    g_watch[id]=cs_get_user_team(id)==CS_TEAM_SPECTATOR ? g_reflex_userid : 0;
    g_watch_life[id]=-1;
    if(g_watch[id]) server_print("Lobby probe spectator joined from its reserved loopback port");
}

public lobby_probe_motd(message,destination,id){
    if(g_dev_spectator_port[id] && local_player(id)) return PLUGIN_HANDLED;
    if(get_cvar_num("rc_lobby_probe_client")!=2 || !local_player(id)) return PLUGIN_CONTINUE;
    new address[32];
    get_user_ip(id,address,charsmax(address),0);
    if(equal(address,"127.0.0.1:27165") || equal(address,"127.0.0.1:27166")) return PLUGIN_HANDLED;
    return PLUGIN_CONTINUE;
}

public probe_menu(data[],task){
    new id=task-11000;
    if(!local_player(id) || get_user_userid(id)!=data[0]) return;
    amxclient_cmd(id,"rc_lobby");
    new old, menu, page;
    player_menu_info(id,old,menu,page);
    if(menu<0) return;
    server_print("Lobby H command opened the team menu");
    choose(id, menu, 4);
    if (!g_hold[g_reflex]) return;
    show_lobby(id);
    player_menu_info(id,old,menu,page);
    if (menu < 0) return;
    choose(id, menu, 2);
    if (g_hold[g_reflex] || g_leader_userid[g_reflex] != get_user_userid(id)) return;
    show_lobby(id);
    player_menu_info(id,old,menu,page);
    if (menu < 0) return;
    choose(id, menu, 3);
    if (!g_roam[g_reflex]) return;
    server_print("Lobby probe confirmed hold, follow and FreeRoam");
    show_lobby(id);
    player_menu_info(id,old,menu,page);
    if (menu < 0) return;
    // Exercise the real menu callback for the opposing-team item.
    choose(id, menu, 7);
}



public bot_menu(id) {
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    new title[80], occupied=get_playersnum(1);
    formatex(title,charsmax(title),"Bot settings | %d/%d slots (%d free)",occupied,get_maxplayers(),get_maxplayers()-occupied);
    new m=menu_create(title,"bot_choice");
    menu_additem(m,"Easy opponents");
    menu_additem(m,"Normal opponents");
    menu_additem(m,"Hard opponents");
    menu_additem(m,"Add CT bot");
    menu_additem(m,"Add T bot");
    menu_additem(m,"Remove all bots");
    menu_display(id,m);
    return PLUGIN_HANDLED;
}
public bot_choice(id,m,item) {
    menu_destroy(m);
    if (!lobby_operator(id) || item<0) return PLUGIN_HANDLED;
    if (item==3) return add_ct(id);
    if (item==4) return add_t(id);
    if (item==5) return clear_bots(id);
    set_cvar_num("yb_difficulty",item*2);
    client_print(id,print_chat,"[ReflexCore] New bot difficulty: %d. Existing players retained.",get_cvar_num("yb_difficulty"));
    return PLUGIN_HANDLED;
}
