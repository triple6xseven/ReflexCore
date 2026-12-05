// One local human explicitly hands over their own usercmd stream. The
// independent fake client retains its navigation, inputs and learning state.
new g_pilot_id, g_pilot_userid, g_pilot_life;
new CsTeams:g_pilot_team;
new Float:g_pilot_angles[3], Float:g_pilot_speed, Float:g_pilot_refresh;
new Float:g_pilot_waypoint[3];
new bool:g_pilot_waypoint_valid;
new g_pilot_buttons, g_pilot_site=NAV_NONE;
new g_pilot_reason[32]="manual", g_pilot_lease[33];
new g_listen_root[100], g_listen_map[32];
new g_pilot_commands, g_pilot_motor_commands, g_pilot_post_commands, g_pilot_stage[16];
new Float:g_pilot_requested_forward, Float:g_pilot_actual_speed;
new g_pilot_stamp, g_pilot_serial, g_pilot_api, g_pilot_ack, g_pilot_expected, g_pilot_applied;
new g_pilot_contact, g_pilot_contact_userid, g_pilot_contact_life;
new g_pilot_attack_requests, g_pilot_attack_delivered, g_pilot_discharges, g_pilot_reloads;
new g_pilot_command_item, g_pilot_command_weapon, g_pilot_command_clip, g_pilot_command_buttons;
new bool:g_pilot_trigger_held;
new Float:g_pilot_weapon_retry;

const PILOT_PISTOLS=(1<<CSW_P228)|(1<<CSW_ELITE)|(1<<CSW_FIVESEVEN)|(1<<CSW_USP)|
    (1<<CSW_GLOCK18)|(1<<CSW_DEAGLE);
const PILOT_FIREARMS=PILOT_PISTOLS|(1<<CSW_SCOUT)|(1<<CSW_XM1014)|(1<<CSW_MAC10)|
    (1<<CSW_AUG)|(1<<CSW_UMP45)|(1<<CSW_SG550)|(1<<CSW_GALIL)|(1<<CSW_FAMAS)|
    (1<<CSW_AWP)|(1<<CSW_MP5NAVY)|(1<<CSW_M249)|(1<<CSW_M3)|(1<<CSW_M4A1)|
    (1<<CSW_TMP)|(1<<CSW_G3SG1)|(1<<CSW_SG552)|(1<<CSW_AK47)|(1<<CSW_P90);

configure_listen_pilot()
{
    if(is_dedicated_server()) return;
    new profile[66];
    get_localinfo("rc_listen_profile",profile,charsmax(profile));
    if(!learning_hash(profile,64)) return;
    formatex(g_listen_root,charsmax(g_listen_root),"addons/reflexlisten/%s",profile);
    new path[116];
    formatex(path,charsmax(path),"%s/map.txt",g_listen_root);
    if(!learning_read_line(path,g_listen_map,charsmax(g_listen_map)) ||
        (!equal(g_listen_map,"de_dust2") && !equal(g_listen_map,"de_reflex_dust2"))){
        g_listen_root[0]=g_listen_map[0]=0;
        return;
    }
    set_cvar_num("rc_lobby_listen",1);
}

bool:pilot_map_ready()
{
    new map[32];get_mapname(map,charsmax(map));
    if(is_dedicated_server()) return bool:equal(map,"de_dust2");
    return bool:(g_listen_root[0] && equal(map,g_listen_map));
}

bool:read_listen_lease(session[33])
{
    if(!g_listen_root[0]) return false;
    new lease[124];formatex(lease,charsmax(lease),"%s/pilot-lease.txt",g_listen_root);
    new size=file_size(lease);
    if(size<32 || size>34) return false;
    new timestamp=GetFileTime(lease,FileTime_LastChange);
    new age=get_systime()-timestamp;
    if(timestamp<=0 || age<0 || age>4) return false;
    new file=fopen(lease,"rt");
    if(!file) return false;
    new value[36];
    fgets(file,value,charsmax(value));fclose(file);trim(value);
    if(strlen(value)!=32) return false;
    for(new n=0;n<32;n++){
        if((value[n]<'0' || value[n]>'9') && (value[n]<'a' || value[n]>'f')) return false;
    }
    copy(session,32,value);
    return true;
}

bool:pilot_host(id)
{
    if(id<1 || id>get_maxplayers() || !get_cvar_num("sv_lan") ||
       !is_user_connected(id) || is_user_bot(id) || is_user_hltv(id) || spectator_client(id)) return false;
    if(is_dedicated_server())
        return local_player(id) && get_cvar_num("rc_lobby_studio");
    new address[32];
    get_user_ip(id,address,charsmax(address),1);
    return id==1 && get_cvar_num("rc_lobby_listen") &&
        (equal(address,"loopback") || equal(address,"127.0.0.1"));
}

// Dedicated F9 stays revoked across deaths and retries until this Studio
// session explicitly reconnects it. Never read the filesystem on a motor tick.
bool:studio_pilot_connected()
{
    new path[]="addons/reflex-lobby/pilot-link.txt";
    new record[48], expected[48];
    if(!g_lr_session[0] || file_size(path)!=42 ||
        !learning_read_line(path,record,charsmax(record))) return false;
    formatex(expected,charsmax(expected),"%s connected",g_lr_session);
    return bool:equal(expected,record);
}

release_pilot(const reason[], bool:notify=true)
{
    new id=g_pilot_id, userid=g_pilot_userid;
    g_pilot_id=g_pilot_userid=g_pilot_life=0;
    g_pilot_expected=0;
    set_pcvar_num(g_pilot_stamp,0);
    g_pilot_speed=g_pilot_refresh=0.0;
    g_pilot_buttons=0;
    g_pilot_site=NAV_NONE;
    g_pilot_waypoint_valid=false;
    g_pilot_lease[0]=0;
    copy(g_pilot_reason,charsmax(g_pilot_reason),reason);
    if(notify && id && is_user_connected(id) && get_user_userid(id)==userid){
        client_print(id,print_center,"Manual");
        client_print(id,print_chat,"[ReflexCore] Manual control (%s).",reason);
    }
}

pilot_death(id)
{
    if(id==g_pilot_id) release_pilot("death");
}

public stop_host_pilot()
{
    if(g_pilot_id) release_pilot("stopped");
    return PLUGIN_HANDLED;
}

check_pilot_scope()
{
    if(!pilot_host(g_pilot_id)){
        release_pilot("owner_lost");
        return;
    }
    if(is_dedicated_server()){
        if(!studio_pilot_connected()) release_pilot("studio_disconnected");
    }else{
        new session[33];
        if(!read_listen_lease(session) || !equal(session,g_pilot_lease))
            release_pilot("studio_disconnected");
    }
}

write_pilot_fields(file)
{
    if(is_dedicated_server())
        fprintf(file,"pilot_link=%s^n",studio_pilot_connected() ? "connected" : "disconnected");
    fprintf(file,"pilot_mode=%s^npilot_userid=%d^npilot_life=%d^npilot_reason=%s^n",
        g_pilot_id ? (g_pilot_applied ? "active" : "pending") : "manual",g_pilot_userid,g_pilot_life,g_pilot_reason);
    new host=g_pilot_id;
    if(!host){
        for(new id=1;id<=get_maxplayers();id++){
            if(!pilot_host(id)) continue;
            if(host){host=0;break;}
            host=id;
        }
    }
    if(host){
        new address[48], ip[32], port[8], Float:point[3];
        get_user_ip(host,address,charsmax(address));
        strtok(address,ip,charsmax(ip),port,charsmax(port),':');
        new CsTeams:team=cs_get_user_team(host);
        fprintf(file,"host_userid=%d^nhost_life=%d^nhost_port=%d^nhost_team=%s^n",
            get_user_userid(host),g_player_life[host],str_to_num(port),team==CS_TEAM_T ? "t" :
            (team==CS_TEAM_CT ? "ct" : (team==CS_TEAM_SPECTATOR ? "spectator" : "none")));
        if(is_user_alive(host)){
            pev(host,pev_origin,point);
            fprintf(file,"host_pose=%d,%d,%d^n",floatround(point[0]),floatround(point[1]),floatround(point[2]));
        }
    }
    if(g_pilot_id){
        fprintf(file,"pilot_stage=%s^npilot_cmd_count=%d^npilot_moves=%d^npilot_posts=%d^n",
            g_pilot_stage,g_pilot_commands,g_pilot_motor_commands,g_pilot_post_commands);
        fprintf(file,"pilot_forward=%.2f^npilot_actual_speed=%.2f^n",g_pilot_requested_forward,g_pilot_actual_speed);
        fprintf(file,"pilot_applied=%d^n",g_pilot_applied);
        fprintf(file,"pilot_attack_requests=%d^npilot_attack_delivered=%d^npilot_discharges=%d^npilot_reloads=%d^n",
            g_pilot_attack_requests,g_pilot_attack_delivered,g_pilot_discharges,g_pilot_reloads);
    }
    if(owned_reflex() && is_user_alive(g_reflex)){
        new Float:point[3];pev(g_reflex,pev_origin,point);
        fprintf(file,"teammate_userid=%d^nteammate_pose=%d,%d,%d^n",get_user_userid(g_reflex),
            floatround(point[0]),floatround(point[1]),floatround(point[2]));
    }
}

write_listen_pilot_status()
{
    new session[33];
    if(!get_cvar_num("sv_lan") || !read_listen_lease(session)) return;
    new path[124];formatex(path,charsmax(path),"%s/pilot-status.txt",g_listen_root);
    new file=fopen(path,"wt");
    if(!file) return;
    fprintf(file,"schema=reflexcore.cs16.listen-pilot.v1^nsession=%s^n",session);
    write_pilot_fields(file);
    fclose(file);
}

public toggle_pilot(id)
{
    if(id<1 || id>get_maxplayers() || !is_user_connected(id)) return PLUGIN_HANDLED;
    if(id==g_pilot_id && get_user_userid(id)==g_pilot_userid){
        release_pilot("f9");
        return PLUGIN_HANDLED;
    }
    if(!pilot_host(id)){
        client_print(id,print_chat,"[ReflexCore] Manual. Connect the local player through Studio first.");
        return PLUGIN_HANDLED;
    }
    if(is_dedicated_server() && !studio_pilot_connected()){
        copy(g_pilot_reason,charsmax(g_pilot_reason),"studio_disconnected");
        client_print(id,print_chat,"[ReflexCore] Manual. Reconnect Reflex to your player in Studio to enable F9.");
        return PLUGIN_HANDLED;
    }
    new CsTeams:team=cs_get_user_team(id);
    if(!is_user_alive(id) || (team!=CS_TEAM_T && team!=CS_TEAM_CT) || g_pilot_id){
        if(!g_pilot_id) copy(g_pilot_reason,charsmax(g_pilot_reason),"join_live_team");
        client_print(id,print_chat,"[ReflexCore] Join T or CT alive. Only one local player can use autopilot.");
        return PLUGIN_HANDLED;
    }
    if(!pilot_map_ready() || !g_nav_count || (g_nav_site[0]==NAV_NONE && g_nav_site[1]==NAV_NONE)){
        copy(g_pilot_reason,charsmax(g_pilot_reason),"route_unavailable");
        client_print(id,print_chat,"[ReflexCore] Manual. This build requires the prepared Dust II routes.");
        return PLUGIN_HANDLED;
    }
    if(get_pcvar_num(g_pilot_api)!=1){
        copy(g_pilot_reason,charsmax(g_pilot_reason),"adapter_missing");
        client_print(id,print_chat,"[ReflexCore] Manual. This server needs the compatible movement adapter.");
        return PLUGIN_HANDLED;
    }
    if(!is_dedicated_server() && !read_listen_lease(g_pilot_lease)){
        copy(g_pilot_reason,charsmax(g_pilot_reason),"studio_disconnected");
        client_print(id,print_chat,"[ReflexCore] Manual. Connect Studio to this listen server first.");
        return PLUGIN_HANDLED;
    }
    g_pilot_id=id;
    g_pilot_userid=get_user_userid(id);
    g_pilot_life=g_player_life[id];
    g_pilot_team=team;
    g_pilot_refresh=0.0;
    g_pilot_commands=g_pilot_motor_commands=g_pilot_post_commands=g_pilot_expected=g_pilot_applied=0;
    g_pilot_attack_requests=g_pilot_attack_delivered=g_pilot_discharges=g_pilot_reloads=0;
    g_pilot_contact=g_pilot_contact_userid=g_pilot_contact_life=0;
    g_pilot_weapon_retry=0.0;
    g_pilot_trigger_held=false;
    g_pilot_requested_forward=g_pilot_actual_speed=0.0;
    copy(g_pilot_stage,charsmax(g_pilot_stage),"waiting_cmd");
    copy(g_pilot_reason,charsmax(g_pilot_reason),"f9");
    pev(id,pev_v_angle,g_pilot_angles);
    client_print(id,print_center,"Autopilot requested");
    client_print(id,print_chat,"[ReflexCore] Waiting for a movement tick. Press F9 or move to return to manual.");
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

bool:pilot_firearm(weapon)
{
    return weapon>0 && weapon<=CSW_P90 && bool:(PILOT_FIREARMS&(1<<weapon));
}

pilot_active_item(id,&weapon,&clip)
{
    new item=get_ent_data_entity(id,"CBasePlayer","m_pActiveItem");
    weapon=clip=0;
    if(pev_valid(item)!=2 || pev(item,pev_owner)!=id) return 0;
    weapon=cs_get_weapon_id(item);
    if(pilot_firearm(weapon)) clip=cs_get_weapon_ammo(item);
    return item;
}

pilot_select_firearm(id,previous,Float:now)
{
    if(now<g_pilot_weapon_retry) return;
    g_pilot_weapon_retry=now+0.6;
    for(new slot=1;slot<=2;slot++){
        new item=get_ent_data_entity(id,"CBasePlayer","m_rgpPlayerItems",slot);
        // The inventory lists are normally one item per slot.
        for(new n=0;n<4 && pev_valid(item)==2;n++){
            if(pev(item,pev_owner)!=id) break;
            new weapon=cs_get_weapon_id(item);
            if(weapon!=previous && pilot_firearm(weapon) &&
                (cs_get_weapon_ammo(item)>0 || cs_get_user_bpammo(id,weapon)>0)){
                new name[24];
                if(get_weaponname(weapon,name,charsmax(name))) engclient_cmd(id,name);
                return;
            }
            item=get_ent_data_entity(item,"CBasePlayerItem","m_pNext");
        }
    }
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
    g_pilot_contact=contact;
    new clip,weapon;
    pilot_active_item(id,weapon,clip);
    if(contact){
        copy(g_pilot_stage,charsmax(g_pilot_stage),"contact");
        g_pilot_contact_userid=get_user_userid(contact);
        g_pilot_contact_life=g_player_life[contact];
        new Float:dx=target[0]-eye[0],Float:dy=target[1]-eye[1];
        new Float:punch[3];pev(id,pev_punchangle,punch);
        g_pilot_angles[0]=floatclamp(-floatatan2(target[2]-eye[2],floatsqroot(dx*dx+dy*dy),degrees)-punch[0],-67.0,67.0);
        g_pilot_angles[1]=angle_delta(floatatan2(dy,dx,degrees)-punch[1],0.0);
        if(!pilot_firearm(weapon) || (clip<=0 && cs_get_user_bpammo(id,weapon)<=0))
            pilot_select_firearm(id,weapon,get_gametime());
    }else if(g_pilot_team==CS_TEAM_T && user_has_weapon(id,CSW_C4) && (cs_get_user_mapzones(id)&CS_MAPZONE_BOMBTARGET)){
        copy(g_pilot_stage,charsmax(g_pilot_stage),"plant");
        if(weapon==CSW_C4) g_pilot_buttons=IN_ATTACK;
        else engclient_cmd(id,"weapon_c4");
    }else if(pilot_waypoint(id,origin,point,trace)){
        copy(g_pilot_stage,charsmax(g_pilot_stage),"move");
        g_pilot_angles[0]=0.0;
        g_pilot_angles[1]=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
        g_pilot_speed=180.0;
    }else copy(g_pilot_stage,charsmax(g_pilot_stage),g_pilot_site!=NAV_NONE &&
        nav_at(origin,g_nav_node[g_pilot_site],22.0) ? "at_site" : "no_route");
    free_tr2(trace);
}

pilot_combat_buttons(id,weapon,clip)
{
    if(!g_pilot_contact) return g_pilot_buttons;
    new contact=g_pilot_contact;
    if(!known_enemy(contact,g_pilot_team,id) || get_user_userid(contact)!=g_pilot_contact_userid ||
        g_player_life[contact]!=g_pilot_contact_life || !pilot_firearm(weapon)) return 0;
    if(clip<=0) return cs_get_user_bpammo(id,weapon)>0 ? IN_RELOAD : 0;
    // Stock pistols require a released trigger between attempts. Preserve
    // continuous automatic fire for firearms that accept a held trigger.
    if(g_pilot_trigger_held && (PILOT_PISTOLS&(1<<weapon))) return 0;
    new Float:eye[3],Float:punch[3],Float:angle[3],Float:direction[3],Float:end[3],trace=create_tr2();
    eye_position(id,eye);
    pev(id,pev_punchangle,punch);
    angle[0]=g_pilot_angles[0]+punch[0];
    angle[1]=g_pilot_angles[1]+punch[1];
    engfunc(EngFunc_MakeVectors,angle);
    global_get(glb_v_forward,direction);
    for(new axis=0;axis<3;axis++) end[axis]=eye[axis]+direction[axis]*2300.0;
    new bool:clear=visible_hit(contact,eye,end,trace,false,id);
    free_tr2(trace);
    return clear ? IN_ATTACK : 0;
}

public pilot_command(id,cmd,seed)
{
    if(!g_pilot_id || id!=g_pilot_id) return FMRES_IGNORED;
    g_pilot_expected=0;
    if(g_pilot_commands<1000000) g_pilot_commands++;
    if(!is_user_alive(id) ||
        get_user_userid(id)!=g_pilot_userid || g_player_life[id]!=g_pilot_life || cs_get_user_team(id)!=g_pilot_team){
        release_pilot("player_changed");
        return FMRES_IGNORED;
    }
    new Float:manual_forward,Float:manual_side,Float:manual_up;
    get_uc(cmd,UC_ForwardMove,manual_forward);
    get_uc(cmd,UC_SideMove,manual_side);
    get_uc(cmd,UC_UpMove,manual_up);
    if(floatabs(manual_forward)>1.0 || floatabs(manual_side)>1.0 || floatabs(manual_up)>1.0 ||
        (get_uc(cmd,UC_Buttons)&(IN_ATTACK|IN_ATTACK2|IN_JUMP|IN_USE|IN_FORWARD|IN_BACK|IN_MOVELEFT|IN_MOVERIGHT|IN_DUCK|IN_RELOAD))){
        release_pilot("manual_input");
        return FMRES_IGNORED;
    }
    if(g_frozen){
        copy(g_pilot_stage,charsmax(g_pilot_stage),"round_frozen");
        g_pilot_requested_forward=0.0;
        return FMRES_IGNORED;
    }
    new Float:now=get_gametime();
    if(now>=g_pilot_refresh){
        pilot_intent(id);
        g_pilot_refresh=now+(g_pilot_contact ? 0.045 : 0.15);
    }
    set_uc(cmd,UC_ViewAngles,g_pilot_angles);
    set_uc(cmd,UC_ForwardMove,g_pilot_speed);
    get_uc(cmd,UC_ForwardMove,g_pilot_requested_forward);
    if(g_pilot_requested_forward>0.0 && g_pilot_motor_commands<1000000) g_pilot_motor_commands++;
    g_pilot_command_item=pilot_active_item(id,g_pilot_command_weapon,g_pilot_command_clip);
    g_pilot_command_buttons=pilot_combat_buttons(id,g_pilot_command_weapon,g_pilot_command_clip);
    g_pilot_trigger_held=bool:(g_pilot_command_buttons&IN_ATTACK);
    if(g_pilot_trigger_held && pilot_firearm(g_pilot_command_weapon) &&
        g_pilot_attack_requests<1000000) g_pilot_attack_requests++;
    set_uc(cmd,UC_Buttons,get_uc(cmd,UC_Buttons)|g_pilot_command_buttons);
    set_pev(id,pev_angles,g_pilot_angles);
    set_pev(id,pev_fixangle,1);
    // One exactly representable stamp binds the PM_Move handoff to this
    // accepted CmdStart. Untouched human input never creates a new stamp.
    g_pilot_serial=g_pilot_serial%65535+1;
    g_pilot_expected=g_pilot_serial*32+id-1;
    set_pcvar_num(g_pilot_stamp,g_pilot_expected);
    return FMRES_HANDLED;
}

public pilot_command_end(id)
{
    if(id==g_pilot_id && g_pilot_id && is_user_alive(id) && get_user_userid(id)==g_pilot_userid &&
        g_player_life[id]==g_pilot_life){
        if(g_pilot_expected && get_pcvar_num(g_pilot_ack)==g_pilot_expected){
            if(!g_pilot_applied) client_print(id,print_center,"Autopilot active");
            if(g_pilot_applied<1000000) g_pilot_applied++;
        }
        if(g_pilot_expected && pilot_firearm(g_pilot_command_weapon)){
            new buttons=pev(id,pev_button);
            if((g_pilot_command_buttons&buttons&IN_ATTACK) && g_pilot_attack_delivered<1000000)
                g_pilot_attack_delivered++;
            new weapon,clip,item=pilot_active_item(id,weapon,clip);
            if(item && item==g_pilot_command_item && weapon==g_pilot_command_weapon){
                if((g_pilot_command_buttons&IN_ATTACK) && clip<g_pilot_command_clip && g_pilot_discharges<1000000)
                    g_pilot_discharges+=g_pilot_command_clip-clip;
                if(clip>g_pilot_command_clip && g_pilot_reloads<1000000) g_pilot_reloads++;
            }
        }
        g_pilot_expected=0;
        new Float:velocity[3];
        pev(id,pev_velocity,velocity);
        g_pilot_actual_speed=floatsqroot(velocity[0]*velocity[0]+velocity[1]*velocity[1]);
        if(g_pilot_post_commands<1000000) g_pilot_post_commands++;
    }
    return FMRES_IGNORED;
}
