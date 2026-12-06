// This build uses the server console's existing authority. It does not
// register player commands or delegate console execution to player flags.
bool:owner_bots_routes_ready()
{
    new map[32];
    get_mapname(map, charsmax(map));
    return equal(map,"de_dust2") && g_nav_count>1 && g_nav_site[0]>=0 &&
        g_nav_site[1]>=0 && g_nav_site[0]!=g_nav_site[1];
}

bool:owner_bots_remove()
{
    if(!owned_reflex()) return true;
    new bot=g_reflex, userid=g_reflex_userid;
    remove_reflex();
    if(is_user_connected(bot) && is_user_bot(bot) && get_user_userid(bot)==userid){
        // Keep the exact owner available for a later console cleanup retry.
        g_reflex=bot;
        g_reflex_userid=userid;
        g_owner_bots_enabled=false;
        return false;
    }
    return true;
}

public manage_owner_bots()
{
    if(!is_dedicated_server()) return PLUGIN_HANDLED;
    new action[12];
    if(read_argc()==2) read_argv(1,action,charsmax(action));
    if(equal(action,"status")){
        server_print("[ReflexCore] Owner bots: %s. Reflex bot: %s.",
            g_owner_bots_enabled ? "enabled" : "disabled",owned_reflex() ? "present" : "absent");
    }else if(equal(action,"enable")){
        if(!g_owner_bots_enabled && owned_reflex()){
            server_print("[ReflexCore] Remove the previous Reflex bot before enabling control.");
        }else if(!owner_bots_routes_ready()){
            server_print("[ReflexCore] Owner bots require the prepared Dust II routes.");
        }else{
            g_owner_bots_enabled=true;
            server_print("[ReflexCore] Owner bot commands enabled.");
        }
    }else if(equal(action,"disable") || equal(action,"remove")){
        if(equal(action,"disable")) g_owner_bots_enabled=false;
        if(owner_bots_remove()) server_print("[ReflexCore] No owned Reflex bot remains.");
        else server_print("[ReflexCore] Removal is unconfirmed. Control is disabled; retry remove.");
    }else if(equal(action,"add_t") || equal(action,"add_ct")){
        if(!g_owner_bots_enabled || !owner_bots_routes_ready()){
            server_print("[ReflexCore] Enable owner bots on the prepared Dust II map first.");
        }else if(owned_reflex()){
            server_print("[ReflexCore] A Reflex bot already occupies the supported single slot.");
        }else if(get_playersnum(1)>=get_maxplayers()-1){
            server_print("[ReflexCore] Leave at least one free slot for a human player.");
        }else{
            new CsTeams:team=equal(action,"add_t") ? CS_TEAM_T : CS_TEAM_CT;
            if(join_reflex(_:team,0) && owned_reflex()){
                actor_order("objective");
                server_print("[ReflexCore] The server admitted the owned Reflex bot.");
            }else{
                server_print("[ReflexCore] The server did not admit a verified Reflex bot.");
            }
        }
    }else{
        server_print("[ReflexCore] Usage: rc_reflex_owner_bots <status|enable|add_t|add_ct|remove|disable>");
    }
    return PLUGIN_HANDLED;
}

public owner_bots_round_end()
{
    g_frozen=true;
}

public plugin_end()
{
    g_owner_bots_enabled=false;
    if(!owner_bots_remove()) server_print("[ReflexCore] Owned bot removal was unconfirmed during plugin shutdown.");
}
