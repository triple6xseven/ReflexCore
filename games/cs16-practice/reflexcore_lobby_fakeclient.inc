#if defined REFLEXCORE_OWNER_BOTS_BUILD
new g_owner_slot, g_owner_userid, g_owner_slot_serial;
new bool:g_owner_disconnected;
new g_owner_active[PLAYER_LIMIT+1], g_owner_active_serial[PLAYER_LIMIT+1];

owner_bots_actor_userid(slot)
{
    return g_owner_active[slot];
}

bool:owner_bots_current(slot)
{
    new userid=g_owner_active[slot];
    return userid>0 && is_user_connected(slot) && is_user_bot(slot) &&
        get_user_userid(slot)==userid && pev_valid(slot) && pev_serial(slot)==g_owner_active_serial[slot];
}

bool:owner_bots_active_reserved(slot)
{
    new userid=g_owner_active[slot];
    if(!userid) return false;
    new observed=get_user_userid(slot);
    if(observed>0) return observed==userid && (!pev_valid(slot) || pev_serial(slot)==g_owner_active_serial[slot]);
    return (is_user_connected(slot) || is_user_connecting(slot) ||
        (pev_valid(slot) && (pev(slot,pev_flags)&FL_FAKECLIENT))) &&
        (!pev_valid(slot) || pev_serial(slot)==g_owner_active_serial[slot]);
}

owner_bots_commit_slot(slot)
{
    g_owner_removing[slot]=false;
    g_owner_active[slot]=g_owner_userid;
    g_owner_active_serial[slot]=g_owner_slot_serial;
    g_owner_slot=g_owner_userid=g_owner_slot_serial=0;
    g_owner_disconnected=false;
}


owner_bots_observe_disconnect(id)
{
    if(id==g_owner_slot && (g_owner_userid<=0 || get_user_userid(id)==g_owner_userid))
        g_owner_disconnected=true;
}

owner_bots_reserve_slot(bot)
{
    g_owner_slot=bot;
    g_owner_slot_serial=pev_serial(bot);
    g_owner_userid=get_user_userid(bot);
    g_owner_disconnected=false;
}

bool:owner_bots_allocation_current(bot)
{
    if(bot!=g_owner_slot || g_owner_disconnected || !pev_valid(bot) ||
        pev_serial(bot)!=g_owner_slot_serial) return false;

    // During this synchronous admission the engine may publish the userid late.
    // Once the call returns, cleanup never adopts a newly observed identity.
    new userid=get_user_userid(bot);
    if(g_owner_userid>0) return userid==g_owner_userid;
    if(userid>0) g_owner_userid=userid;
    return true;
}

bool:owner_bots_slot_reserved()
{
    if(!g_owner_slot) return false;
    // Without a positive original userid, the engine operation is uncertain.
    if(g_owner_userid<=0) return true;
    new slot=g_owner_slot, userid=get_user_userid(slot);
    if(userid==g_owner_userid) return true;
    if(userid<=0 && (is_user_connected(slot) || is_user_connecting(slot) ||
        (!g_owner_disconnected && pev_valid(slot) && (pev(slot,pev_flags)&FL_FAKECLIENT)))) return true;
    g_owner_slot=g_owner_userid=g_owner_slot_serial=0;
    g_owner_disconnected=false;
    return false;
}

bool:owner_bots_matches_slot(slot,userid)
{
    return slot>0 && slot==g_owner_slot && userid>0 && userid==g_owner_userid &&
        !g_owner_disconnected && get_user_userid(slot)==userid && pev_valid(slot) &&
        pev_serial(slot)==g_owner_slot_serial &&
        // The GameDLL can clear the edict flag while a connected bot joins.
        (is_user_connected(slot) ? is_user_bot(slot)!=0 : (pev(slot,pev_flags)&FL_FAKECLIENT)!=0);
}
#endif

create_lobby_player(const name[],team)
{
    if (get_playersnum(1) >= get_maxplayers()) return 0;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(owner_bots_slot_reserved()) return 0;
#endif
    new reject[128],bot=engfunc(EngFunc_CreateFakeClient,name);
    if(bot<=0) return 0;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    owner_bots_reserve_slot(bot);
    if(!owner_bots_allocation_current(bot)) return 0;
#endif
    engfunc(EngFunc_FreeEntPrivateData,bot);
    dllfunc(MetaFunc_CallGameEntity,"player",bot);
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!owner_bots_allocation_current(bot)) return 0;
#endif
    if(!dllfunc(DLLFunc_ClientConnect,bot,name,"127.0.0.1",reject)){
#if defined REFLEXCORE_OWNER_BOTS_BUILD
        owner_bots_allocation_current(bot);
#else
        new userid=get_user_userid(bot);
        if(userid>0) server_cmd("kick #%d",userid);
#endif
        return 0;
    }
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!owner_bots_allocation_current(bot)) return 0;
#endif
    dllfunc(DLLFunc_ClientPutInServer,bot);
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!owner_bots_allocation_current(bot) || g_owner_userid<=0 ||
        !is_user_connected(bot) || !is_user_bot(bot)) return 0;
#endif
    set_pev(bot,pev_flags,pev(bot,pev_flags)|FL_FAKECLIENT|FL_CLIENT);
    new Float:angles[3],value[2];
    num_to_str(team,value,charsmax(value));
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=4;i++){
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
#if defined REFLEXCORE_OWNER_BOTS_BUILD
        if(!owner_bots_allocation_current(bot)) return 0;
#endif
    }
    engclient_cmd(bot,"jointeam",value);
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!owner_bots_allocation_current(bot)) return 0;
#endif
    engclient_cmd(bot,"joinclass","1");
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!owner_bots_allocation_current(bot)) return 0;
#endif
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=0;i++){
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
#if defined REFLEXCORE_OWNER_BOTS_BUILD
        if(!owner_bots_allocation_current(bot)) return 0;
#endif
    }
    if(_:cs_get_user_team(bot)==team) return bot;
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
    if(get_user_userid(bot)>0) server_cmd("kick #%d",get_user_userid(bot));
#endif
    return 0;
}
