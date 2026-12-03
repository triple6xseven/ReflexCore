// One opted-in human on the owned Studio server. The bot keeps its own
// commands, navigation state, observations and learning identities.
new g_pilot_id, g_pilot_userid, g_pilot_life;
new CsTeams:g_pilot_team;
new Float:g_pilot_angles[3], Float:g_pilot_speed, Float:g_pilot_refresh;
new Float:g_pilot_waypoint[3];
new bool:g_pilot_waypoint_valid;
new g_pilot_buttons, g_pilot_site=NAV_NONE;

release_pilot(id)
{
    g_pilot_id=g_pilot_userid=g_pilot_life=0;
    g_pilot_speed=g_pilot_refresh=0.0;
    g_pilot_buttons=0;
    g_pilot_site=NAV_NONE;
    g_pilot_waypoint_valid=false;
    if(is_user_connected(id)) client_print(id,print_chat,"[ReflexCore] Manual control.");
}

public toggle_pilot(id)
{
    if(!local_player(id)) return PLUGIN_HANDLED;
    if(id==g_pilot_id && get_user_userid(id)==g_pilot_userid){
        release_pilot(id);
        return PLUGIN_HANDLED;
    }
    new ip[32];
    get_user_ip(id,ip,charsmax(ip),1);
    if(!get_cvar_num("rc_lobby_studio") || !equal(ip,"127.0.0.1")){
        client_print(id,print_chat,"[ReflexCore] Autopilot requires the private Studio lobby.");
        return PLUGIN_HANDLED;
    }
    new CsTeams:team=cs_get_user_team(id);
    if(!is_user_alive(id) || (team!=CS_TEAM_T && team!=CS_TEAM_CT) || g_pilot_id){
        client_print(id,print_chat,"[ReflexCore] Autopilot needs a live local player and an available controller.");
        return PLUGIN_HANDLED;
    }
    g_pilot_id=id;
    g_pilot_userid=get_user_userid(id);
    g_pilot_life=g_player_life[id];
    g_pilot_team=team;
    g_pilot_refresh=0.0;
    pev(id,pev_v_angle,g_pilot_angles);
    client_print(id,print_center,"Autopilot active");
    client_print(id,print_chat,"[ReflexCore] Autopilot on. Press F9 or move to return to manual control.");
    return PLUGIN_HANDLED;
}

bool:pilot_waypoint(id,const Float:origin[3],Float:point[3],trace)
{
    if(g_pilot_site==NAV_NONE){
        for(new site=0;site<2;site++){
            new node=g_nav_site[site];
            if(node!=NAV_NONE && (g_pilot_site==NAV_NONE ||
                get_distance_f(origin,g_nav_node[node])<get_distance_f(origin,g_nav_node[g_pilot_site]))) g_pilot_site=node;
        }
    }
    if(g_pilot_site==NAV_NONE || nav_at(origin,g_nav_node[g_pilot_site],22.0)) return false;
    if(g_pilot_waypoint_valid && !nav_at(origin,g_pilot_waypoint,18.0) &&
        nav_walk(origin,g_pilot_waypoint,trace,id)){
        copy_point(point,g_pilot_waypoint);
        return true;
    }
    g_pilot_waypoint_valid=false;
    if(nav_walk(origin,g_nav_node[g_pilot_site],trace,id)){
        copy_point(point,g_nav_node[g_pilot_site]);
        return true;
    }
    static Float:cost[NAV_LIMIT], parents[NAV_LIMIT];
    nav_goal_costs(g_nav_node[g_pilot_site],trace,cost,parents,id,NAV_NONE,NAV_NONE);
    new Float:best=999999.0, selected=NAV_NONE;
    for(new node=0;node<g_nav_count;node++){
        if(nav_at(origin,g_nav_node[node],18.0)) continue;
        new Float:score=cost[node]+get_distance_f(origin,g_nav_node[node]);
        if(score>=best || !nav_walk(origin,g_nav_node[node],trace,id)) continue;
        best=score;selected=node;
    }
    if(selected==NAV_NONE) return false;
    copy_point(point,g_nav_node[selected]);
    copy_point(g_pilot_waypoint,point);
    g_pilot_waypoint_valid=true;
    return true;
}

pilot_intent(id)
{
    new Float:origin[3],Float:eye[3],Float:point[3],Float:target[3],Float:best=2048.0;
    new trace=create_tr2(), contact;
    pev(id,pev_origin,origin);
    eye_position(id,eye);
    for(new other=1;other<=get_maxplayers();other++){
        if(!known_enemy(other,g_pilot_team,id)) continue;
        pev(other,pev_origin,point);
        new Float:distance=get_distance_f(eye,point);
        if(distance>=best || floatabs(angle_delta(floatatan2(point[1]-eye[1],point[0]-eye[0],degrees),
            g_pilot_angles[1]))>80.0 || !visible_body(other,eye,point,trace,id)) continue;
        best=distance;contact=other;
        copy_point(target,point);
    }
    g_pilot_buttons=0;g_pilot_speed=0.0;
    new clip,reserve,weapon=get_user_weapon(id,clip,reserve);
    if(contact){
        new Float:dx=target[0]-eye[0],Float:dy=target[1]-eye[1];
        g_pilot_angles[0]=floatclamp(-floatatan2(target[2]-eye[2],floatsqroot(dx*dx+dy*dy),degrees),-67.0,67.0);
        g_pilot_angles[1]=floatatan2(dy,dx,degrees);
        if(clip>0 && weapon!=CSW_C4 && weapon!=CSW_KNIFE) g_pilot_buttons=IN_ATTACK;
        else if(clip==0 && reserve>0) g_pilot_buttons=IN_RELOAD;
    }else if(g_pilot_team==CS_TEAM_T && user_has_weapon(id,CSW_C4) && (cs_get_user_mapzones(id)&CS_MAPZONE_BOMBTARGET)){
        if(weapon==CSW_C4) g_pilot_buttons=IN_ATTACK;
        else engclient_cmd(id,"weapon_c4");
    }else if(pilot_waypoint(id,origin,point,trace)){
        g_pilot_angles[0]=0.0;
        g_pilot_angles[1]=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
        g_pilot_speed=180.0;
    }
    free_tr2(trace);
}

public pilot_command(id,cmd,seed)
{
    if(!g_pilot_id || id!=g_pilot_id) return FMRES_IGNORED;
    if(!local_player(id) || !get_cvar_num("rc_lobby_studio") || !is_user_alive(id) ||
        get_user_userid(id)!=g_pilot_userid || g_player_life[id]!=g_pilot_life || cs_get_user_team(id)!=g_pilot_team){
        release_pilot(id);
        return FMRES_IGNORED;
    }
    new Float:manual_forward,Float:manual_side;
    get_uc(cmd,UC_ForwardMove,manual_forward);
    get_uc(cmd,UC_SideMove,manual_side);
    if(floatabs(manual_forward)>1.0 || floatabs(manual_side)>1.0 ||
        (get_uc(cmd,UC_Buttons)&(IN_ATTACK|IN_ATTACK2|IN_JUMP|IN_USE))){
        release_pilot(id);
        return FMRES_IGNORED;
    }
    if(g_frozen) return FMRES_IGNORED;
    new Float:now=get_gametime();
    if(now>=g_pilot_refresh){
        pilot_intent(id);
        g_pilot_refresh=now+0.15;
    }
    set_uc(cmd,UC_ViewAngles,g_pilot_angles);
    set_uc(cmd,UC_ForwardMove,g_pilot_speed);
    set_uc(cmd,UC_Buttons,g_pilot_buttons);
    set_pev(id,pev_angles,g_pilot_angles);
    set_pev(id,pev_fixangle,1);
    return FMRES_HANDLED;
}
