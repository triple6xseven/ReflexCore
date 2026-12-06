#define PLUGIN_HANDLED 1
#define charsmax(%1) (sizeof(%1)-1)
#pragma rational Float
enum CsTeams { CS_TEAM_T=1, CS_TEAM_CT=2 }
native floatcmp(Float:a,Float:b);

new bool:g_owner_bots_enabled, bool:g_frozen, bool:g_dedicated=true, bool:g_correct_map=true;
new g_reflex, g_reflex_userid, g_live_userid, g_nav_count=4, g_nav_site[2]={2,3};
new g_argc=2, g_action[12], g_occupied, g_join_calls, g_kick_calls, g_team, g_order_calls;
new bool:g_remove_works=true;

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
stock is_user_connected(id){return id==3 && g_live_userid>0;}
stock is_user_bot(id){return id==3 && g_live_userid>0;}
stock get_user_userid(id){return id==3 ? g_live_userid : 0;}
stock bool:owned_reflex(){return is_user_bot(g_reflex) && g_reflex_userid==g_live_userid;}
stock bool:join_reflex(team,leader){
    if(leader) return false;
    g_join_calls++;
    g_team=team;
    g_reflex=3;
    g_reflex_userid=g_live_userid=17;
    return true;
}
stock actor_order(const order[]){if(equal(order,"objective")) g_order_calls++;}
stock remove_reflex(){
    if(owned_reflex() && ++g_kick_calls && g_remove_works) g_live_userid=0;
    g_reflex=g_reflex_userid=0;
}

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
    if(g_join_calls || g_owner_bots_enabled) return __LINE__;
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
    if(g_join_calls) return __LINE__;
    g_argc=2;g_occupied=3;
    exercise("add_ct");
    if(g_join_calls) return __LINE__;
    g_occupied=2;
    exercise("add_ct");
    exercise("add_t");
    if(g_join_calls!=1 || g_team!=_:CS_TEAM_CT || g_order_calls!=1) return __LINE__;
    g_remove_works=false;
    exercise("remove");
    exercise("enable");
    if(g_owner_bots_enabled || !owned_reflex() || g_kick_calls!=1) return __LINE__;
    g_remove_works=true;
    exercise("remove");
    if(owned_reflex() || g_kick_calls!=2) return __LINE__;
    exercise("enable");
    exercise("add_t");
    if(g_join_calls!=2 || g_team!=_:CS_TEAM_T || g_order_calls!=2) return __LINE__;
    g_live_userid=18;
    exercise("disable");
    if(g_owner_bots_enabled || g_kick_calls!=2 || g_live_userid!=18) return __LINE__;
    g_live_userid=0;
    exercise("enable");
    exercise("add_ct");
    plugin_end();
    if(g_owner_bots_enabled || owned_reflex() || g_kick_calls!=3) return __LINE__;
    owner_bots_round_end();
    return g_frozen ? 0 : __LINE__;
}
