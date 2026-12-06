// This build uses the server console's existing authority. It does not
// register player commands or delegate console execution to player flags.
new bool:g_owner_bots_busy;

bool:owner_bots_routes_ready()
{
    new map[32];
    get_mapname(map, charsmax(map));
    return equal(map,"de_dust2") && g_nav_count>1 && g_nav_site[0]>=0 &&
        g_nav_site[1]>=0 && g_nav_site[0]!=g_nav_site[1];
}

bool:owner_bots_remove()
{
    if(g_reflex>0){
        g_reflex=g_reflex_userid=g_leader_userid=0;
        reset_actor_life();
    }
    if(!owner_bots_slot_reserved()) return true;
    new slot=g_owner_slot, userid=g_owner_userid;
    if(owner_bots_matches_slot(slot,userid)){
        server_cmd("kick #%d",userid);
        server_exec();
    }
    if(!owner_bots_slot_reserved()) return true;
    g_owner_bots_enabled=false;
    return false;
}

public manage_owner_bots()
{
    if(!is_dedicated_server() || g_owner_bots_busy) return PLUGIN_HANDLED;
    g_owner_bots_busy=true;
    new action[12];
    if(read_argc()==2) read_argv(1,action,charsmax(action));
    if(equal(action,"status")){
        server_print("[ReflexCore] Owner bots: %s. Reflex bot: %s.",
            g_owner_bots_enabled ? "enabled" : "disabled",
            owned_reflex() ? "present" : (owner_bots_slot_reserved() ? "cleanup pending" : "absent"));
    }else if(equal(action,"enable")){
        if(!owned_reflex() && owner_bots_slot_reserved()){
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
        else if(g_owner_userid>0)
            server_print("[ReflexCore] Removal is unconfirmed. Control is disabled; retry remove.");
        else
            server_print("[ReflexCore] No verified userid. Check the server console before restarting the dedicated server.");
    }else if(equal(action,"add_t") || equal(action,"add_ct")){
        if(!g_owner_bots_enabled || !owner_bots_routes_ready()){
            server_print("[ReflexCore] Enable owner bots on the prepared Dust II map first.");
        }else if(owned_reflex()){
            server_print("[ReflexCore] A Reflex bot already occupies the supported single slot.");
        }else if(owner_bots_slot_reserved()){
            server_print("[ReflexCore] Resolve the previous Reflex bot cleanup before adding another.");
        }else if(get_playersnum(1)>=get_maxplayers()-1){
            server_print("[ReflexCore] Leave at least one free slot for a human player.");
        }else{
            new CsTeams:team=equal(action,"add_t") ? CS_TEAM_T : CS_TEAM_CT;
            if(join_reflex(_:team,0) && owned_reflex()){
                actor_order("objective");
                server_print("[ReflexCore] The server admitted the owned Reflex bot.");
            }else{
                server_print("[ReflexCore] The server did not admit a verified Reflex bot.");
                if(!owner_bots_remove())
                    server_print("[ReflexCore] Cleanup is unconfirmed. Control is disabled; use status or remove.");
            }
        }
    }else{
        server_print("[ReflexCore] Usage: rc_reflex_owner_bots <status|enable|add_t|add_ct|remove|disable>");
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
