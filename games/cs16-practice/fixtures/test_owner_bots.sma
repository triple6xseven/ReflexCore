#define PLUGIN_HANDLED 1
#define REFLEXCORE_OWNER_BOTS_BUILD
#define charsmax(%1) (sizeof(%1)-1)
#pragma rational Float
enum CsTeams { CS_TEAM_T=1, CS_TEAM_CT=2 }
enum { EngFunc_CreateFakeClient, EngFunc_FreeEntPrivateData, EngFunc_RunPlayerMove }
enum { MetaFunc_CallGameEntity, DLLFunc_ClientConnect, DLLFunc_ClientPutInServer }
enum { pev_flags, FL_FAKECLIENT, FL_CLIENT }
native floatcmp(Float:a,Float:b);

new bool:g_owner_bots_enabled, bool:g_frozen, bool:g_dedicated=true, bool:g_correct_map=true;
new g_reflex, g_reflex_userid, g_leader_userid, g_nav_count=4, g_nav_site[2]={2,3};
new g_argc=2, g_action[12], g_occupied, g_create_calls, g_kick_calls, g_put_calls, g_order_calls;
new g_live_userid, g_live_serial, g_next_userid=17, g_joining_state, g_team, g_queued_userid;
new bool:g_slot_busy, bool:g_connected, bool:g_live_bot, bool:g_fake_flag, bool:g_remove_works=true;
new bool:g_connect_works=true, bool:g_join_works=true, bool:g_create_works=true;
new bool:g_replace_during_connect, bool:g_reenter_console;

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
stock get_mapname(name[],limit){assign_text(name,g_correct_map ? "de_dust2" : "other",limit);}
stock read_argc(){return g_argc;}
stock read_argv(index,arg[],limit){if(index==1) assign_text(arg,g_action,limit);}
stock server_print(const format[],any:...){return format[0];}
stock get_playersnum(connecting){return connecting ? g_occupied : 0;}
stock get_maxplayers(){return 4;}
stock is_user_connected(id){return id==3 && g_connected;}
stock is_user_connecting(id){return id==3 && !g_connected && g_slot_busy && g_live_userid>0;}
stock is_user_bot(id){return id==3 && g_live_bot;}
stock get_user_userid(id){return id==3 ? g_live_userid : 0;}
stock pev_serial(id){return id==3 ? g_live_serial : 0;}
stock pev_valid(id){return id==3 && g_slot_busy;}
stock pev(id,field){return field==pev_flags && id==3 && g_fake_flag ? FL_FAKECLIENT : 0;}
stock set_pev(id,field,flags){if(id==3 && field==pev_flags) g_fake_flag=bool:(flags&FL_FAKECLIENT);}
stock bool:owned_reflex(){return owner_bots_matches_slot(g_reflex,g_reflex_userid) &&
    is_user_connected(g_reflex) && is_user_bot(g_reflex);}
stock reset_actor_life(){}
stock engfunc(op,any:...){
    if(op!=EngFunc_CreateFakeClient) return 1;
    g_create_calls++;
    if(!g_create_works || g_slot_busy) return 0;
    g_slot_busy=g_live_bot=g_fake_flag=true;
    g_live_userid=0; // AMXX has not registered this client before ClientConnect.
    g_live_serial++;
    g_joining_state=4;
    return 3;
}
stock dllfunc(op,any:...){
    if(op==DLLFunc_ClientConnect){
        if(g_replace_during_connect){
            owner_bots_observe_disconnect(3);
            g_live_serial++;
            g_live_userid=93;
            g_connected=true;
            g_live_bot=false;
        }else g_live_userid=g_next_userid;
        return g_connect_works;
    }
    if(op==DLLFunc_ClientPutInServer){
        g_put_calls++;
        g_connected=true;
    }
    return 1;
}
stock get_ent_data(id,const player[],const field[]){
    return id==3 && player[0] && field[0] ? g_joining_state : 0;
}
stock num_to_str(value,text[],limit){if(limit>=1){text[0]='0'+value;text[1]=0;}}
stock engclient_cmd(id,const command[],const value[]){
    if(id==3 && g_join_works){
        if(equal(command,"jointeam")) g_team=value[0]-'0';
        if(equal(command,"joinclass")){g_joining_state=0;g_fake_flag=false;}
    }
}
stock CsTeams:cs_get_user_team(id){return CsTeams:(id==3 ? g_team : 0);}
stock server_cmd(const format[],userid){
    if(equal(format,"kick #%d")){g_kick_calls++;g_queued_userid=userid;}
}
stock server_exec(){
    if(g_reenter_console) manage_owner_bots();
    if(g_remove_works && g_queued_userid==g_live_userid && g_queued_userid>0){
        owner_bots_observe_disconnect(3);
        g_slot_busy=g_live_bot=g_connected=false;
        g_live_userid=g_team=0;
    }
    g_queued_userid=0;
}

#include "reflexcore_lobby_fakeclient.inc"

stock bool:join_reflex(team,leader){
    if(leader) return false;
    new bot=create_lobby_player("ReflexCore [BOT]",team);
    if(!bot) return false;
    g_reflex=bot;
    g_reflex_userid=get_user_userid(bot);
    return true;
}
stock actor_order(const order[]){if(equal(order,"objective")) g_order_calls++;}

#include "reflexcore_owner_bots.inc"

exercise(const action[]){
    assign_text(g_action,action,charsmax(g_action));
    manage_owner_bots();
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
    g_correct_map=true;g_nav_site[1]=g_nav_site[0];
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
    if(g_create_calls!=1 || g_team!=_:CS_TEAM_CT || g_order_calls!=1 || g_fake_flag || !owned_reflex()) return __LINE__;
    g_live_bot=false;
    g_fake_flag=true;
    // A connected player needs the AMXX bot witness even if the raw flag is set.
    if(owned_reflex() || owner_bots_matches_slot(3,g_live_userid) || !owner_bots_slot_reserved()) return __LINE__;
    g_live_bot=true;
    g_fake_flag=false;
    g_live_serial++;
    // Neither actor control nor cleanup owns a different edict with the same numeric userid.
    if(owned_reflex() || owner_bots_matches_slot(3,g_live_userid) || !owner_bots_slot_reserved()) return __LINE__;
    g_live_serial--;
    g_leader_userid=42;
    g_remove_works=false;
    exercise("remove");
    exercise("enable");
    if(g_owner_bots_enabled || owned_reflex() || !owner_bots_slot_reserved() ||
        g_kick_calls!=1 || g_leader_userid) return __LINE__;
    g_remove_works=true;
    exercise("remove");
    if(owned_reflex() || owner_bots_slot_reserved() || g_kick_calls!=2) return __LINE__;
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=2 || g_team!=_:CS_TEAM_T || g_order_calls!=2) return __LINE__;
    g_live_userid=18;
    exercise("disable");
    if(g_owner_bots_enabled || g_kick_calls!=2 || g_live_userid!=18) return __LINE__;
    g_live_userid=g_team=0;
    g_connected=g_slot_busy=g_live_bot=false;
    exercise("enable");
    exercise("add_ct");
    plugin_end();
    if(g_owner_bots_enabled || owned_reflex() || g_kick_calls!=3) return __LINE__;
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
    if(g_create_calls!=5 || g_kick_calls!=4 || g_put_calls!=3 || g_live_userid ||
        owner_bots_slot_reserved() || !g_owner_bots_enabled) return __LINE__;
    g_reenter_console=false;
    // Rejected team join after PutInServer, with an unconfirmed first kick.
    g_connect_works=true;
    g_join_works=false;
    g_remove_works=false;
    exercise("add_t");
    exercise("enable");
    exercise("add_ct");
    if(g_create_calls!=6 || g_kick_calls!=5 || g_put_calls!=4 || g_owner_bots_enabled ||
        owned_reflex() || g_owner_userid!=17 || !owner_bots_slot_reserved()) return __LINE__;
    g_live_userid=18; // The slot has been reused before retry.
    exercise("remove");
    if(g_kick_calls!=5 || g_live_userid!=18 || owner_bots_slot_reserved()) return __LINE__;
    g_live_userid=g_team=0;
    g_connected=g_slot_busy=g_live_bot=false;
    // The slot is replaced during GameDLL admission, before it can be mutated again.
    g_replace_during_connect=true;
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=7 || g_kick_calls!=5 || g_put_calls!=4 || g_owner_bots_enabled ||
        !owner_bots_slot_reserved() || g_live_userid!=93 || g_live_bot) return __LINE__;
    // Reset the isolated fixture as if the owned server process had restarted.
    g_owner_slot=g_owner_userid=0;
    g_live_userid=g_team=0;
    g_connected=g_slot_busy=g_live_bot=false;
    g_replace_during_connect=false;
    g_connect_works=false;
    g_next_userid=0;
    exercise("enable");
    exercise("add_ct");
    exercise("remove");
    g_live_userid=100; // A late identity does not authorize kicking that occupant.
    exercise("remove");
    exercise("enable");
    exercise("add_t");
    if(g_create_calls!=8 || g_kick_calls!=5 || g_put_calls!=4 || g_owner_bots_enabled ||
        !owner_bots_slot_reserved() || g_owner_userid>0 || g_live_userid!=100) return __LINE__;
    owner_bots_round_end();
    return g_frozen ? 0 : __LINE__;
}
