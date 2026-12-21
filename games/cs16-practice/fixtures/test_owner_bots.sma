#define PLUGIN_HANDLED 1
#if !defined EXPECTED_OWNER_LIMIT
    #define EXPECTED_OWNER_LIMIT 4
#endif
#define PLAYER_LIMIT (EXPECTED_OWNER_LIMIT+2)
#define FIRST_SLOT 3
#define SECOND_SLOT 4
#define REFLEXCORE_OWNER_BOTS_BUILD
#define charsmax(%1) (sizeof(%1)-1)
#pragma rational Float
enum CsTeams { CS_TEAM_T=1, CS_TEAM_CT=2 }
enum { EngFunc_CreateFakeClient, EngFunc_FreeEntPrivateData, EngFunc_RunPlayerMove }
enum { MetaFunc_CallGameEntity, DLLFunc_ClientConnect, DLLFunc_ClientPutInServer }
enum { pev_flags, FL_FAKECLIENT, FL_CLIENT }
native floatcmp(Float:a,Float:b);

new bool:g_owner_bots_enabled, bool:g_frozen, bool:g_dedicated=true, bool:g_correct_map=true;
new g_player_life[PLAYER_LIMIT+1], g_nav_count=4, g_nav_site[2]={2,3};
new bool:g_owner_removing[PLAYER_LIMIT+1];
new g_maxplayers=4, g_argc=2, g_action[12], g_argument[12], g_occupied, g_create_calls, g_kick_calls, g_put_calls, g_order_calls;
new g_live_userid[PLAYER_LIMIT+1], g_live_serial[PLAYER_LIMIT+1], g_team[PLAYER_LIMIT+1];
new g_joining_state[PLAYER_LIMIT+1], g_allocating, g_next_userid=17, g_queued_userid;
new g_ordered[PLAYER_LIMIT+1], bool:g_no_control_before_kick;
new bool:g_slot_busy[PLAYER_LIMIT+1], bool:g_connected[PLAYER_LIMIT+1];
new bool:g_live_bot[PLAYER_LIMIT+1], bool:g_fake_flag[PLAYER_LIMIT+1], bool:g_remove_works=true;
new bool:g_connect_works=true, bool:g_join_works=true, bool:g_create_works=true;
new bool:g_replace_during_connect, bool:g_reenter_console, bool:g_allocate_distinct_userids;
new g_fail_create_call, g_fail_team_call, g_failed_kick_userid, g_flip_team_call;
new g_fill_seat_call, g_lose_route_call;
new g_preset_admitted, g_preset_rolled_back, g_preset_rollback_incomplete;

stock equal(const a[],const b[]){
    new i;
    while(a[i] && a[i]==b[i]) i++;
    return a[i]==b[i];
}
stock assign_text(target[],const text[],limit){
    new i;
    while(i<limit && text[i]){target[i]=text[i];i++;}
    target[i]=0;
}
stock is_dedicated_server(){return g_dedicated;}
new bool:g_other_package_map;
#if defined REFLEXCORE_PRIVATE_OWNER_MATCH_BUILD
new g_lan=1;
stock get_cvar_num(const name[]){return equal(name,"sv_lan") ? g_lan : 0;}
#endif
stock get_mapname(name[],limit){
    if(!g_correct_map){assign_text(name,"other",limit);return;}
#if defined REFLEXCORE_PRIVATE_OWNER_MATCH_BUILD
    assign_text(name,g_other_package_map ? "de_dust2" : "de_reflex_dust2",limit);
#else
    assign_text(name,g_other_package_map ? "de_reflex_dust2" : "de_dust2",limit);
#endif
}
stock read_argc(){return g_argc;}
stock read_argv(index,arg[],limit){assign_text(arg,index==1 ? g_action : g_argument,limit);}
stock server_print(const format[],any:...){
    if(equal(format,"[ReflexCore] Preset admitted: %d T and %d CT Reflex bots.")) g_preset_admitted++;
    if(equal(format,"[ReflexCore] Preset refused. Its admissions were rolled back.")) g_preset_rolled_back++;
    if(equal(format,"[ReflexCore] Preset refused. Rollback incomplete. Check status and retry remove."))
        g_preset_rollback_incomplete++;
    return format[0];
}
stock get_playersnum(connecting){
    new count=g_occupied;
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++)
        if(connecting ? g_slot_busy[slot] : g_connected[slot]) count++;
    return count;
}
stock get_maxplayers(){return g_maxplayers;}
stock is_user_connected(id){return g_connected[id];}
stock is_user_connecting(id){return !g_connected[id] && g_slot_busy[id] && g_live_userid[id]>0;}
stock is_user_bot(id){return g_live_bot[id];}
stock get_user_userid(id){return g_live_userid[id];}
stock pev_serial(id){return g_live_serial[id];}
stock pev_valid(id){return g_slot_busy[id];}
stock pev(id,field){return field==pev_flags && g_fake_flag[id] ? FL_FAKECLIENT : 0;}
stock set_pev(id,field,flags){if(field==pev_flags) g_fake_flag[id]=bool:(flags&FL_FAKECLIENT);}
stock bool:is_str_num(const text[]){
    if(!text[0]) return false;
    for(new i;text[i];i++) if(text[i]<'0' || text[i]>'9') return false;
    return true;
}
stock str_to_num(const text[]){
    new value;
    for(new i;text[i]>='0' && text[i]<='9';i++) value=10*value+text[i]-'0';
    return value;
}
stock bool:owned_actor(actor){
    return actor>0 && actor<=PLAYER_LIMIT && !g_owner_removing[actor] && owner_bots_current(actor);
}
stock clear_client(slot){
    g_slot_busy[slot]=g_connected[slot]=g_live_bot[slot]=g_fake_flag[slot]=false;
    g_live_userid[slot]=g_team[slot]=0;
}
stock engfunc(op,any:...){
    if(op!=EngFunc_CreateFakeClient) return 1;
    g_create_calls++;
    if(!g_create_works || g_create_calls==g_fail_create_call) return 0;
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++){
        if(g_slot_busy[slot]) continue;
        g_allocating=slot;
        g_slot_busy[slot]=g_live_bot[slot]=g_fake_flag[slot]=true;
        g_live_userid[slot]=0; // ClientConnect is where this fixture observes the userid.
        g_live_serial[slot]++;
        g_joining_state[slot]=4;
        return slot;
    }
    return 0;
}
stock dllfunc(op,any:...){
    new slot=g_allocating;
    if(op==DLLFunc_ClientConnect){
        if(g_replace_during_connect){
            owner_bots_observe_disconnect(slot);
            g_live_serial[slot]++;
            g_live_userid[slot]=93;
            g_connected[slot]=true;
            g_live_bot[slot]=false;
        }else{
            g_live_userid[slot]=g_next_userid;
            if(g_allocate_distinct_userids) g_next_userid++;
        }
        return g_connect_works;
    }
    if(op==DLLFunc_ClientPutInServer){
        g_put_calls++;
        g_connected[slot]=true;
    }
    return 1;
}
stock get_ent_data(id,const player[],const field[]){return player[0] && field[0] ? g_joining_state[id] : 0;}
stock strlen(const text[]){
    new length;
    while(text[length]) length++;
    return length;
}
stock num_to_str(value,text[],limit){
    new digits[11],count;
    if(value<0){assign_text(text,"-",limit);return;}
    do{
        digits[count++]='0'+value%10;
        value/=10;
    }while(value);
    new written;
    while(written<limit && count) text[written++]=digits[--count];
    text[written]=0;
}
stock engclient_cmd(id,const command[],const value[]){
    if(g_join_works && g_create_calls!=g_fail_team_call){
        if(equal(command,"jointeam")) g_team[id]=value[0]-'0';
        if(equal(command,"joinclass")){
            g_joining_state[id]=0;
            g_fake_flag[id]=false;
            if(g_create_calls==g_flip_team_call) g_team[FIRST_SLOT]=_:CS_TEAM_CT;
            if(g_create_calls==g_fill_seat_call) g_occupied++;
            if(g_create_calls==g_lose_route_call) g_correct_map=false;
        }
    }
}
stock CsTeams:cs_get_user_team(id){return CsTeams:g_team[id];}
stock server_cmd(const format[],userid){
    if(equal(format,"kick #%d")){g_kick_calls++;g_queued_userid=userid;}
}
#include "reflexcore_lobby_fakeclient.inc"

stock server_exec(){
    if(g_reenter_console) manage_owner_bots();
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++){
        if(g_queued_userid<=0 || g_queued_userid!=g_live_userid[slot]) continue;
        g_no_control_before_kick=!owned_actor(slot);
        if(g_remove_works && g_queued_userid!=g_failed_kick_userid){
            owner_bots_observe_disconnect(slot);
            // Model the production disconnect callback's exact active identity check.
            if(g_owner_active[slot]==g_live_userid[slot] && g_owner_active_serial[slot]==g_live_serial[slot])
                g_owner_active[slot]=g_owner_active_serial[slot]=0;
            clear_client(slot);
        }
        break;
    }
    g_queued_userid=0;
}

stock join_reflex(team,leader){
    if(leader) return 0;
    new bot=create_lobby_player("ReflexCore [BOT]",team);
    if(!bot) return 0;
    owner_bots_commit_slot(bot);
    g_player_life[bot]++;
    return bot;
}
stock actor_order(actor,const order[]){
    if(equal(order,"objective")){
        g_order_calls++;
        g_ordered[actor]++;
    }
}
#include "reflexcore_owner_bots.inc"

exercise(const action[],const argument[]=""){
    assign_text(g_action,action,charsmax(g_action));
    if(argument[0]){
        assign_text(g_argument,argument,charsmax(g_argument));
        g_argc=3;
    }
    manage_owner_bots();
    if(argument[0]) g_argc=2;
}

main()
{
    // The existing VM runner completes native registration through its first binding.
    if(floatcmp(1.0,1.0)!=0) return __LINE__;
    exercise("add_ct");
    if(g_create_calls || g_owner_bots_enabled) return __LINE__;
    g_dedicated=false;
    exercise("enable");
    if(g_owner_bots_enabled) return __LINE__;
    g_dedicated=true;g_correct_map=false;
    exercise("enable");
    if(g_owner_bots_enabled) return __LINE__;
    g_correct_map=true;g_other_package_map=true;
    exercise("enable");
    if(g_owner_bots_enabled || g_create_calls) return __LINE__;
    g_other_package_map=false;
#if defined REFLEXCORE_PRIVATE_OWNER_MATCH_BUILD
    g_lan=0;
    exercise("enable");
    if(g_owner_bots_enabled || g_create_calls) return __LINE__;
    g_lan=1;
#endif
    g_nav_site[1]=g_nav_site[0];
    exercise("enable");
    if(g_owner_bots_enabled) return __LINE__;
    g_nav_site[1]=3;
    exercise("enable");
    if(!g_owner_bots_enabled) return __LINE__;
    g_argc=3;
    exercise("add_ct");
    if(g_create_calls) return __LINE__;
    g_argc=2;g_occupied=3;
    exercise("add_ct");
    if(g_create_calls) return __LINE__;
    g_occupied=2;
    exercise("add_ct");
    exercise("add_t");
    if(g_create_calls!=1 || g_team[FIRST_SLOT]!=_:CS_TEAM_CT || g_order_calls!=1 || g_fake_flag[FIRST_SLOT] || !owned_actor(FIRST_SLOT)) return __LINE__;
    g_live_bot[FIRST_SLOT]=false;
    g_fake_flag[FIRST_SLOT]=true;
    // A connected player needs the AMXX bot witness even if the raw flag is set.
    if(owned_actor(FIRST_SLOT) || owner_bots_current(FIRST_SLOT) || g_owner_active[FIRST_SLOT]!=17) return __LINE__;
    g_live_bot[FIRST_SLOT]=true;
    g_fake_flag[FIRST_SLOT]=false;
    g_live_serial[FIRST_SLOT]++;
    // Neither actor control nor cleanup owns a different edict with the same numeric userid.
    if(owned_actor(FIRST_SLOT) || owner_bots_current(FIRST_SLOT) || g_owner_active[FIRST_SLOT]!=17) return __LINE__;
    g_live_serial[FIRST_SLOT]--;
    g_remove_works=false;
    exercise("remove");
    exercise("enable");
    if(!g_owner_bots_enabled || owned_actor(FIRST_SLOT) || !g_owner_removing[FIRST_SLOT] ||
        g_kick_calls!=1 || !g_no_control_before_kick) return __LINE__;
    g_remove_works=true;
    exercise("remove");
    if(owned_actor(FIRST_SLOT) || owner_bots_slot_reserved() || g_kick_calls!=2) return __LINE__;
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=2 || g_team[FIRST_SLOT]!=_:CS_TEAM_T || g_order_calls!=2) return __LINE__;
    g_live_userid[FIRST_SLOT]=18;
    exercise("disable");
    if(g_owner_bots_enabled || g_kick_calls!=2 || g_live_userid[FIRST_SLOT]!=18) return __LINE__;
    clear_client(FIRST_SLOT);
    exercise("enable");
    exercise("add_ct");
    plugin_end();
    if(g_owner_bots_enabled || owned_actor(FIRST_SLOT) || g_kick_calls!=3) return __LINE__;
    // A verdict of no admission is safe only when the exact allocated slot is released.
    g_owner_bots_busy=false;
    exercise("enable");
    g_create_works=false;
    exercise("add_t");
    if(g_create_calls!=4 || g_kick_calls!=3 || owner_bots_slot_reserved() || !g_owner_bots_enabled) return __LINE__;
    g_create_works=true;
    g_connect_works=false;
    g_reenter_console=true;
    exercise("add_t");
    if(g_create_calls!=5 || g_kick_calls!=4 || g_put_calls!=3 || g_live_userid[FIRST_SLOT] ||
        owner_bots_slot_reserved() || !g_owner_bots_enabled) return __LINE__;
    g_reenter_console=false;
    // Rejected team join after PutInServer, with an unconfirmed first kick.
    g_connect_works=true;
    g_join_works=false;
    g_remove_works=false;
    exercise("add_t");
    exercise("enable");
    exercise("add_ct");
    if(g_create_calls!=6 || g_kick_calls!=5 || g_put_calls!=4 || !g_owner_bots_enabled ||
        owned_actor(FIRST_SLOT) || g_owner_userid!=17 || !owner_bots_slot_reserved() || g_owner_active[FIRST_SLOT]) return __LINE__;
    g_live_userid[FIRST_SLOT]=18; // The slot has been reused before retry.
    exercise("remove");
    if(g_kick_calls!=5 || g_live_userid[FIRST_SLOT]!=18 || owner_bots_slot_reserved()) return __LINE__;
    clear_client(FIRST_SLOT);
    // The slot is replaced during GameDLL admission, before it can be mutated again.
    g_replace_during_connect=true;
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=7 || g_kick_calls!=5 || g_put_calls!=4 || !g_owner_bots_enabled ||
        !owner_bots_slot_reserved() || g_live_userid[FIRST_SLOT]!=93 || g_live_bot[FIRST_SLOT]) return __LINE__;
    // Reset the isolated fixture as if the owned server process had restarted.
    g_owner_slot=g_owner_userid=g_owner_slot_serial=0;
    clear_client(FIRST_SLOT);
    g_replace_during_connect=false;
    g_connect_works=false;
    g_next_userid=0;
    exercise("enable");
    exercise("add_ct");
    exercise("remove");
    g_live_userid[FIRST_SLOT]=100; // A late identity does not authorize kicking that occupant.
    exercise("remove");
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=8 || g_kick_calls!=5 || g_put_calls!=4 || !g_owner_bots_enabled ||
        !owner_bots_slot_reserved() || g_owner_userid>0 || g_live_userid[FIRST_SLOT]!=100) return __LINE__;
    // Restart the isolated fixture, then fill both seats with distinct engine identities.
    g_owner_slot=g_owner_userid=g_owner_slot_serial=0;
    clear_client(FIRST_SLOT);
    g_connect_works=true;
    g_join_works=true;
    g_next_userid=101;
    g_occupied=1; // Reserve a human seat while the fixture exposes four engine slots.
    new create_before=g_create_calls,kick_before=g_kick_calls,order_before=g_order_calls;
    exercise("add_ct");
    g_next_userid=102;
    exercise("add_t");
    exercise("add_ct");
    if(g_create_calls!=create_before+2 || g_order_calls!=order_before+2 ||
        !owned_actor(FIRST_SLOT) || !owned_actor(SECOND_SLOT) ||
        owner_bots_actor_userid(FIRST_SLOT)!=101 || owner_bots_actor_userid(SECOND_SLOT)!=102 ||
        g_team[FIRST_SLOT]!=_:CS_TEAM_CT || g_team[SECOND_SLOT]!=_:CS_TEAM_T ||
        g_ordered[SECOND_SLOT]!=1) return __LINE__;
    new second_life=g_player_life[SECOND_SLOT],second_serial=g_live_serial[SECOND_SLOT];
    // Invalid targeting and reentry must not remove the other actor.
    exercise("remove","101x");
    exercise("remove","0101");
    exercise("remove","4294967397"); // Would wrap to the live userid 101.
    if(g_kick_calls!=kick_before) return __LINE__;
    g_remove_works=false;
    g_reenter_console=true;
    exercise("remove","101");
    if(!g_no_control_before_kick || g_kick_calls!=kick_before+1 || !g_owner_bots_enabled ||
        owned_actor(FIRST_SLOT) || !g_owner_removing[FIRST_SLOT] ||
        !owned_actor(SECOND_SLOT) || g_owner_removing[SECOND_SLOT]) return __LINE__;
    exercise("add_ct");
    if(g_create_calls!=create_before+2) return __LINE__;
    g_remove_works=true;
    g_reenter_console=false;
    exercise("remove","101");
    if(g_kick_calls!=kick_before+2 || g_owner_active[FIRST_SLOT] || g_slot_busy[FIRST_SLOT] ||
        !owned_actor(SECOND_SLOT) || g_player_life[SECOND_SLOT]!=second_life ||
        g_live_userid[SECOND_SLOT]!=102 || g_live_serial[SECOND_SLOT]!=second_serial) return __LINE__;
    exercise("disable");
    if(g_owner_bots_enabled || owned_actor(SECOND_SLOT) || g_kick_calls!=kick_before+3) return __LINE__;
    // A free human seat must remain even when the roster has reached its own cap.
    g_maxplayers=PLAYER_LIMIT;
    g_occupied=0;
    exercise("enable");
    create_before=g_create_calls;
    kick_before=g_kick_calls;
    order_before=g_order_calls;
    new lives[PLAYER_LIMIT+1],serials[PLAYER_LIMIT+1];
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++){
        g_next_userid=201+slot-FIRST_SLOT;
        exercise(slot%2 ? "add_ct" : "add_t");
        if(!owned_actor(slot) || owner_bots_actor_userid(slot)!=g_next_userid ||
            g_team[slot]!=_:(slot%2 ? CS_TEAM_CT : CS_TEAM_T)) return __LINE__;
        lives[slot]=g_player_life[slot];
        serials[slot]=g_live_serial[slot];
    }
    exercise("add_ct");
    if(g_create_calls!=create_before+EXPECTED_OWNER_LIMIT || g_order_calls!=order_before+EXPECTED_OWNER_LIMIT ||
        g_kick_calls!=kick_before) return __LINE__;
    exercise("remove","203");
    if(g_kick_calls!=kick_before+1 || !g_no_control_before_kick || g_slot_busy[5] || owner_bots_actor_userid(5)) return __LINE__;
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++){
        if(slot==5) continue;
        if(!owned_actor(slot) || owner_bots_actor_userid(slot)!=201+slot-FIRST_SLOT ||
            g_player_life[slot]!=lives[slot] || g_live_serial[slot]!=serials[slot]) return __LINE__;
    }
    exercise("disable");
    if(g_owner_bots_enabled || g_kick_calls!=kick_before+EXPECTED_OWNER_LIMIT || get_playersnum(1)) return __LINE__;
    // Presets leave unrelated engine clients in place and use the same authority.
    g_maxplayers=6;
    g_occupied=1;
    g_allocate_distinct_userids=true;
    g_next_userid=301;
    create_before=g_create_calls;
    kick_before=g_kick_calls;
    order_before=g_order_calls;
    exercise("preset","duel"); // Disabled.
    exercise("enable");
    exercise("preset","4v4");
    g_correct_map=false;
    exercise("preset","duel");
    g_correct_map=true;
    g_occupied=2;
    exercise("preset","2v2"); // Would consume the human seat.
    if(g_create_calls!=create_before || g_kick_calls!=kick_before || g_order_calls!=order_before) return __LINE__;
    g_occupied=1;
    exercise("preset","duel");
    if(g_preset_admitted!=1 || !owned_actor(FIRST_SLOT) || !owned_actor(SECOND_SLOT) ||
        owner_bots_actor_userid(FIRST_SLOT)!=301 || owner_bots_actor_userid(SECOND_SLOT)!=302 ||
        g_team[FIRST_SLOT]!=_:CS_TEAM_T || g_team[SECOND_SLOT]!=_:CS_TEAM_CT) return __LINE__;
    exercise("preset","2v2");
    if(g_create_calls!=create_before+2 || g_kick_calls!=kick_before || g_order_calls!=order_before+2) return __LINE__;
    exercise("remove");

    exercise("preset","2v2");
    if(g_preset_admitted!=2 || g_create_calls!=create_before+6 || get_playersnum(1)!=5) return __LINE__;
    for(new slot=FIRST_SLOT;slot<=g_maxplayers;slot++){
        if(!owned_actor(slot) || owner_bots_actor_userid(slot)!=303+slot-FIRST_SLOT ||
            g_team[slot]!=_:(slot%2 ? CS_TEAM_T : CS_TEAM_CT)) return __LINE__;
    }
    exercise("remove");

    // Do not publish success or apply orders if the engine does not finish the roster.
    kick_before=g_kick_calls;
    order_before=g_order_calls;
    g_fail_create_call=g_create_calls+3;
    exercise("preset","2v2");
    if(g_preset_rolled_back!=1 || g_kick_calls!=kick_before+2 || g_order_calls!=order_before ||
        get_playersnum(1)!=1 || owner_bots_slot_reserved()) return __LINE__;
    g_fail_create_call=0;

    // A later team move invalidates the first bot's team before success.
    kick_before=g_kick_calls;
    g_flip_team_call=g_create_calls+4;
    exercise("preset","2v2");
    if(g_preset_rolled_back!=2 || g_preset_admitted!=2 || g_kick_calls!=kick_before+4 ||
        g_order_calls!=order_before || get_playersnum(1)!=1) return __LINE__;
    g_flip_team_call=0;

    // A failed rollback of the pending seat leaves it quarantined and announced.
    g_fail_team_call=g_create_calls+3;
    g_failed_kick_userid=g_next_userid+2;
    kick_before=g_kick_calls;
    exercise("preset","2v2");
    if(g_preset_rollback_incomplete!=1 || g_kick_calls!=kick_before+3 || g_order_calls!=order_before ||
        owned_actor(FIRST_SLOT) || owned_actor(SECOND_SLOT) || owned_actor(5) ||
        !owner_bots_slot_reserved() || g_owner_userid!=g_failed_kick_userid || get_playersnum(1)!=2) return __LINE__;
    create_before=g_create_calls;
    exercise("preset","duel");
    if(g_create_calls!=create_before) return __LINE__;
    g_failed_kick_userid=0;
    exercise("remove");
    if(owner_bots_slot_reserved() || get_playersnum(1)!=1) return __LINE__;

    // Engine callbacks can change the admission conditions while a bot is joining.
    kick_before=g_kick_calls;
    g_occupied=g_maxplayers-2;
    g_fill_seat_call=g_create_calls+1;
    exercise("add_ct");
    if(g_order_calls!=order_before || g_kick_calls!=kick_before+1 ||
        get_playersnum(1)!=g_maxplayers-1 || owned_actor(FIRST_SLOT)) return __LINE__;

    g_occupied=1;
    g_lose_route_call=g_create_calls+2;
    exercise("preset","duel");
    if(g_preset_admitted!=2 || g_preset_rolled_back!=3 || g_order_calls!=order_before ||
        g_kick_calls!=kick_before+3 || get_playersnum(1)!=1) return __LINE__;

    owner_bots_round_end();
    return g_frozen ? 0 : __LINE__;
}
