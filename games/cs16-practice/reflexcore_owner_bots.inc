// This build uses the server console's existing authority. It does not
// register player commands or delegate console execution to player flags.
#define OWNER_BOT_LIMIT 4
#if defined REFLEXCORE_PRIVATE_OWNER_MATCH_BUILD
    #define OWNER_BOTS_MAP "de_reflex_dust2"
#else
    #define OWNER_BOTS_MAP "de_dust2"
#endif
new bool:g_owner_bots_busy;

bool:owner_bots_routes_ready()
{
    new map[32];
    get_mapname(map, charsmax(map));
#if defined REFLEXCORE_PRIVATE_OWNER_MATCH_BUILD
    if(get_cvar_num("sv_lan")!=1) return false;
#endif
    return equal(map,OWNER_BOTS_MAP) && g_nav_count>1 && g_nav_site[0]>=0 &&
        g_nav_site[1]>=0 && g_nav_site[0]!=g_nav_site[1];
}

bool:owner_bots_release_admission()
{
    if(!owner_bots_slot_reserved()) return true;
    new slot=g_owner_slot, userid=g_owner_userid;
    if(owner_bots_matches_slot(slot,userid)){
        server_cmd("kick #%d",userid);
        server_exec();
    }
    return !owner_bots_slot_reserved();
}

bool:owner_bots_remove(userid=0)
{
    new bool:released=true;
    for(new slot=1;slot<=get_maxplayers();slot++){
        new reserved=g_owner_active[slot];
        if(!reserved || (userid && reserved!=userid)) continue;
        g_owner_removing[slot]=true;
        if(owner_bots_current(slot)){
            server_cmd("kick #%d",reserved);
            server_exec();
        }
        if(owner_bots_active_reserved(slot)){
            released=false;
        }else{
            g_owner_active[slot]=g_owner_active_serial[slot]=0;
            g_owner_removing[slot]=false;
        }
    }
    if(!userid && !owner_bots_release_admission()) released=false;
    return released;
}

bool:owner_bots_room(requested)
{
    return get_playersnum(1)+requested<get_maxplayers();
}

owner_bots_preset(const preset[],count)
{
    new requested;
    if(equal(preset,"duel")) requested=2;
    else if(equal(preset,"2v2")) requested=4;
    else{
        server_print("[ReflexCore] Choose the duel or 2v2 preset.");
        return;
    }
    if(!g_owner_bots_enabled || !owner_bots_routes_ready()){
        server_print("[ReflexCore] Enable owner bots on the prepared Dust II map first.");
        return;
    }
    if(count || owner_bots_slot_reserved()){
        server_print("[ReflexCore] Remove the existing Reflex roster and resolve any incomplete admission first.");
        return;
    }
    if(requested>OWNER_BOT_LIMIT || !owner_bots_room(requested)){
        server_print("[ReflexCore] The preset requires one free human slot after admission.");
        return;
    }

    new slots[OWNER_BOT_LIMIT], userids[OWNER_BOT_LIMIT], serials[OWNER_BOT_LIMIT], admitted;
    while(admitted<requested && owner_bots_room(1)){
        new CsTeams:team=admitted%2 ? CS_TEAM_CT : CS_TEAM_T;
        new actor=join_reflex(_:team,0);
        if(!actor) break;
        slots[admitted]=actor;
        userids[admitted]=g_owner_active[actor];
        serials[admitted]=g_owner_active_serial[actor];
        admitted++;
        if(!owned_actor(actor) || cs_get_user_team(actor)!=team) break;
    }

    // Later engine admissions can change teams or trigger lifecycle callbacks.
    // Reconcile the entire roster before assigning objectives or claiming success.
    new bool:verified=admitted==requested && owner_bots_room(0);
    for(new n=0;n<admitted && verified;n++){
        new actor=slots[n], CsTeams:team=n%2 ? CS_TEAM_CT : CS_TEAM_T;
        verified=owned_actor(actor) && g_owner_active[actor]==userids[n] &&
            g_owner_active_serial[actor]==serials[n] && cs_get_user_team(actor)==team;
    }
    if(verified){
        for(new n=0;n<admitted;n++) actor_order(slots[n],"objective");
        server_print("[ReflexCore] Preset admitted: %d T and %d CT Reflex bots.",requested/2,requested/2);
        return;
    }

    new bool:released=owner_bots_release_admission();
    while(admitted>0){
        new n=--admitted, actor=slots[n];
        if(g_owner_active[actor]!=userids[n] || g_owner_active_serial[actor]!=serials[n]) continue;
        if(!owner_bots_remove(userids[n])) released=false;
    }
    server_print(released ? "[ReflexCore] Preset refused. Its admissions were rolled back." :
        "[ReflexCore] Preset refused. Rollback incomplete; check status and retry remove.");
}

public manage_owner_bots()
{
    if(!is_dedicated_server() || g_owner_bots_busy) return PLUGIN_HANDLED;
    g_owner_bots_busy=true;
    new action[12],argc=read_argc(),count;
    if(argc==2 || argc==3) read_argv(1,action,charsmax(action));
    for(new slot=1;slot<=get_maxplayers();slot++){
        if(g_owner_active[slot]) count++;
    }
    if(argc==2 && equal(action,"status")){
        for(new slot=1;slot<=get_maxplayers();slot++){
            if(!owned_actor(slot)) continue;
            server_print("Reflex roster slot=%d userid=%d life=%d team=%d",
                slot,g_owner_active[slot],g_player_life[slot],_:cs_get_user_team(slot));
        }
        server_print("[ReflexCore] Owner bots: %s. Reflex reservations: %d.",
            g_owner_bots_enabled ? "enabled" : "disabled",count);
    }else if(argc==2 && equal(action,"enable")){
        if(owner_bots_slot_reserved()){
            server_print("[ReflexCore] Remove the previous incomplete allocation first.");
        }else if(!owner_bots_routes_ready()){
            server_print("[ReflexCore] Owner bots require the prepared Dust II routes.");
        }else{
            g_owner_bots_enabled=true;
            server_print("[ReflexCore] Owner bot commands enabled.");
        }
    }else if(argc==3 && equal(action,"preset")){
        new preset[12];
        read_argv(2,preset,charsmax(preset));
        owner_bots_preset(preset,count);
    }else if(equal(action,"remove") || (argc==2 && equal(action,"disable"))){
        new text[12], userid;
        if(argc==3){
            read_argv(2,text,charsmax(text));
            new canonical[12];
            if(strlen(text)<=10 && is_str_num(text)) userid=str_to_num(text);
            num_to_str(userid,canonical,charsmax(canonical));
            if(userid<=0 || !equal(text,canonical)){
                server_print("[ReflexCore] Supply a positive userid to remove one bot.");
                g_owner_bots_busy=false;
                return PLUGIN_HANDLED;
            }
        }
        if(equal(action,"disable")) g_owner_bots_enabled=false;
        if(owner_bots_remove(userid))
            server_print(userid ? "[ReflexCore] No owned Reflex bot remains for that userid." : "[ReflexCore] No owned Reflex bot remains.");
        else server_print("[ReflexCore] Removal is unconfirmed; retry remove.");
    }else if(argc==2 && (equal(action,"add_t") || equal(action,"add_ct"))){
        if(!g_owner_bots_enabled || !owner_bots_routes_ready()){
            server_print("[ReflexCore] Enable owner bots on the prepared Dust II map first.");
        }else if(owner_bots_slot_reserved()){
            server_print("[ReflexCore] Resolve the previous allocation before adding another bot.");
        }else if(count>=OWNER_BOT_LIMIT){
            server_print("[ReflexCore] Reflex roster is full.");
        }else if(!owner_bots_room(1)){
            server_print("[ReflexCore] Leave at least one free slot for a human player.");
        }else{
            new CsTeams:team=equal(action,"add_t") ? CS_TEAM_T : CS_TEAM_CT;
            new actor=join_reflex(_:team,0);
            if(actor && owned_actor(actor)){
                actor_order(actor,"objective");
                server_print("[ReflexCore] The server admitted the owned Reflex bot.");
            }else{
                server_print("[ReflexCore] The server did not admit a verified Reflex bot.");
                if(!owner_bots_release_admission())
                    server_print("[ReflexCore] Cleanup is unconfirmed; use status or remove.");
            }
        }
    }else{
        server_print("[ReflexCore] Usage: rc_reflex_owner_bots <status|enable|add_t|add_ct|preset duel|2v2|remove [userid]|disable>");
    }
    g_owner_bots_busy=false;
    return PLUGIN_HANDLED;
}

public owner_bots_round_end()
{
    g_frozen=true;
}

public plugin_end()
{
    g_owner_bots_enabled=false;
    g_owner_bots_busy=true;
    if(!owner_bots_remove()) server_print("[ReflexCore] Owned bot removal was unconfirmed during plugin shutdown.");
}
