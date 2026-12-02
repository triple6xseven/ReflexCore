#include <fakemeta>
#include <csx>

#define LOBBY_VERSION "1.1"
#define PLAYER_LIMIT 32

new g_reflex, g_reflex_userid, g_leader_userid;
new g_player_life[PLAYER_LIMIT+1], g_round, bool:g_frozen=true;
new bool:g_hold, bool:g_roam, bool:g_precision;
new Float:g_motor_at, Float:g_tactical_at, Float:g_shot_at, Float:g_reload_at;
new Float:g_yaw, Float:g_pitch, Float:g_yaw_velocity, Float:g_pitch_velocity;
new Float:g_move_yaw, Float:g_move_speed, Float:g_spawn_origin[3], Float:g_sensed_until;
new g_contact, g_contact_userid, g_contact_life;
new g_last_weapon, g_buy_attempts, g_burst, g_visible_samples, g_clip_decrements;
new g_probe_contact_ticks, g_probe_ready_ticks, g_probe_fire_requests;
new g_probe_lost_contact, g_probe_aim_refused, g_probe_hits;
new g_cell_transitions, bool:g_travel_reported, Float:g_next_buy;
new bool:g_following, bool:g_anchor_valid, Float:g_anchor[3], Float:g_anchor_at;
new g_goal[20]="follow",g_reason[36]="waiting_for_actor",g_last[32]="none";
new bool:g_probe, g_site_choice = -1;
new bool:g_look_fixed, Float:g_look_point[3];
new g_bomb[14]="unknown", bool:g_plant_observed, Float:g_planted_at;
new g_bomb_ent, g_defuser, g_defuser_life;
new Float:g_last_detection[3], Float:g_detection_at;

#include "reflexcore_lobby_learning.inc"

new Float:g_episode_start, Float:g_episode_distance, Float:g_episode_goal[3], Float:g_episode_last_at;
new g_episode_hp, g_episode_stall;

#include "reflexcore_lobby_navigation.inc"

update_approach(const Float:origin[3],Float:now)
{
    if(!g_lr_in_flight) return;
    if(g_contact || !equal(g_goal,"objective") || g_frozen){
        learning_cancel();
        return;
    }
    new Float:distance=get_distance_f(origin,g_episode_goal);
    new elapsed=floatround((now-g_episode_start)*1000.0);
    if(now-g_nav_progress>0.7 && g_move_speed>0.0) g_episode_stall+=floatround((now-g_episode_last_at)*1000.0);
    g_episode_last_at=now;
    if(elapsed<7900 && distance>35.0) return;
    new progress=clamp(floatround((g_episode_distance-distance)/floatmax(g_episode_distance,1.0)*10000.0),0,10000);
    learning_end(g_round,g_player_life[g_reflex],g_reflex_userid,clamp(elapsed,1,8000),progress,
        min(elapsed,g_episode_stall),clamp(g_episode_hp-get_user_health(g_reflex),0,100),distance<=35.0,false);
}


bool:owned_reflex()
{
    return g_reflex>0 && is_user_connected(g_reflex) && is_user_bot(g_reflex)
        && get_user_userid(g_reflex)==g_reflex_userid;
}

actor_reason(const goal[],const reason[])
{
    copy(g_goal,charsmax(g_goal),goal);
    copy(g_reason,charsmax(g_reason),reason);
}

reset_actor_life()
{
    learning_cancel();
    nav_reset();
    g_tactical_at=g_motor_at=g_shot_at=g_reload_at=g_next_buy=0.0;
    g_yaw_velocity=g_pitch_velocity=g_move_speed=g_anchor_at=0.0;
    g_contact=g_contact_userid=g_contact_life=g_last_weapon=0;
    g_buy_attempts=g_burst=g_visible_samples=g_clip_decrements=g_cell_transitions=0;
    g_probe_contact_ticks=g_probe_ready_ticks=g_probe_fire_requests=0;
    g_probe_lost_contact=g_probe_aim_refused=g_probe_hits=0;
    g_following=g_anchor_valid=g_travel_reported=g_look_fixed=false;
    g_site_choice=-1;
    g_detection_at=g_sensed_until=0.0;
    copy(g_last,charsmax(g_last),"none");
    new Float:angle[3];
    if(owned_reflex()){
        pev(g_reflex,pev_origin,g_spawn_origin);
        pev(g_reflex,pev_v_angle,angle);
    }
    g_yaw=g_move_yaw=angle[1];
    g_pitch=angle[0];
    actor_reason("follow","waiting_for_life");
}

remove_reflex()
{
    if(owned_reflex()){
        server_cmd("kick #%d",g_reflex_userid);
        server_exec();
    }
    g_reflex=g_reflex_userid=g_leader_userid=0;
    reset_actor_life();
}

bool:join_reflex(team,leader)
{
    new reject[128],bot=engfunc(EngFunc_CreateFakeClient,"ReflexCore");
    if(bot<=0) return false;
    engfunc(EngFunc_FreeEntPrivateData,bot);
    dllfunc(MetaFunc_CallGameEntity,"player",bot);
    if(!dllfunc(DLLFunc_ClientConnect,bot,"ReflexCore","127.0.0.1",reject)) return false;
    dllfunc(DLLFunc_ClientPutInServer,bot);
    set_pev(bot,pev_flags,pev(bot,pev_flags)|FL_FAKECLIENT|FL_CLIENT);
    g_reflex=bot;
    g_reflex_userid=get_user_userid(bot);
    g_leader_userid=leader;
    g_hold=g_roam=false;
    reset_actor_life();
    new Float:angles[3],value[2];
    num_to_str(team,value,charsmax(value));
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=4;i++)
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
    engclient_cmd(bot,"jointeam",value);
    engclient_cmd(bot,"joinclass","1");
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=0;i++)
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
    if(_:cs_get_user_team(bot)==team) return true;
    remove_reflex();
    return false;
}

Float:angle_delta(Float:value,Float:current)
{
    new Float:delta=value-current;
    while(delta>180.0) delta-=360.0;
    while(delta< -180.0) delta+=360.0;
    return delta;
}

Float:turn_axis(Float:current,Float:desired,&Float:velocity,Float:dt,Float:limit)
{
    new Float:delta=angle_delta(desired,current);
    new Float:goal=floatclamp(delta*10.0,-limit,limit),Float:step=1100.0*dt;
    velocity+=floatclamp(goal-velocity,-step,step);
    if(floatabs(delta)<=floatabs(velocity*dt) && delta*velocity>0.0){
        velocity=0.0;
        return desired;
    }
    return current+velocity*dt;
}

eye_position(id,Float:out[3])
{
    new Float:offset[3];
    pev(id,pev_origin,out);pev(id,pev_view_ofs,offset);
    out[2]+=offset[2];
}

bool:visible_hit(id,const Float:eye[3],const Float:point[3],trace,bool:head)
{
    engfunc(EngFunc_TraceLine,eye,point,DONT_IGNORE_MONSTERS,g_reflex,trace);
    return get_tr2(trace,TR_pHit)==id && (!head || get_tr2(trace,TR_iHitgroup)==HIT_HEAD);
}

bool:visible_body(id,const Float:eye[3],Float:point[3],trace)
{
    pev(id,pev_origin,point);
    point[2]+=12.0;
    if(visible_hit(id,eye,point,trace,false)) return true;
    eye_position(id,point);
    return visible_hit(id,eye,point,trace,false);
}

bool:visible_head(id,const Float:eye[3],Float:point[3],trace)
{
    // Probe around the current stance-dependent eye position. Only an engine
    // line trace resolving to this player's animated head hitgroup is accepted.
    new Float:anchor[3],Float:right[2];
    eye_position(id,anchor);
    new Float:dx=anchor[0]-eye[0],Float:dy=anchor[1]-eye[1];
    new Float:xy=floatsqroot(dx*dx+dy*dy);
    if(xy<12.0 || xy>1250.0) return false;
    right[0]=-dy/xy;right[1]=dx/xy;
    static const Float:z[] = {2.0,5.0,-2.0,9.0,0.0};
    static const Float:offset[] = {0.0,4.0,-4.0};
    for(new h=0;h<sizeof(z);h++){
        for(new n=0;n<sizeof(offset);n++){
            point[0]=anchor[0]+right[0]*offset[n];
            point[1]=anchor[1]+right[1]*offset[n];
            point[2]=anchor[2]+z[h];
            if(visible_hit(id,eye,point,trace,true)) return true;
        }
    }
    return false;
}

bool:known_enemy(id,CsTeams:team)
{
    if(id<1 || id>get_maxplayers() || id==g_reflex || !is_user_alive(id)) return false;
    new CsTeams:other=cs_get_user_team(id);
    return (other==CS_TEAM_T || other==CS_TEAM_CT) && other!=team;
}

select_contact(CsTeams:team,const Float:eye[3])
{
    new trace=create_tr2(), Float:point[3], Float:best=99999.0, selected;
    for(new id=1;id<=get_maxplayers();id++){
        if(!known_enemy(id,team)) continue;
        pev(id,pev_origin,point);
        new Float:dist=get_distance_f(eye,point);
        new bool:previous=id==g_contact && get_user_userid(id)==g_contact_userid && g_player_life[id]==g_contact_life;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(dist>2048.0) continue;
        if(floatabs(angle_delta(yaw,g_yaw))>(previous ? 110.0 : 80.0)
            && (!previous || g_sensed_until<get_gametime())) continue;
        if(!visible_body(id,eye,point,trace)) continue;
        new Float:score=dist*(previous ? 0.60 : 1.0);
        if(score<best){
            best=score;selected=id;
            copy_point(g_last_detection,point);
        }
    }
    free_tr2(trace);
    if(selected){
        g_contact_userid=get_user_userid(selected);
        g_contact_life=g_player_life[selected];
        g_detection_at=get_gametime();
        g_visible_samples++;
    }
    if(selected!=g_contact || !selected){
        if(selected && g_probe) server_print("Lobby actor acquired visible contact round=%d life=%d",g_round,g_player_life[g_reflex]);
        g_burst=0;
        g_shot_at=floatmax(g_shot_at,get_gametime()+0.12);
    }
    g_contact=selected;
}

bool:line_to(const Float:point[3],const Float:eye[3],actor)
{
    new trace=create_tr2(),Float:f;
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,actor,trace);
    get_tr2(trace,TR_flFraction,f);
    free_tr2(trace);
    return f>=0.985;
}

bool:known_bomb(const Float:eye[3],Float:point[3])
{
    if(!g_plant_observed) return false;
    new entity=0,model[48];
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","grenade"))>0){
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_c4.mdl")) continue;
        pev(entity,pev_origin,point);point[2]+=18.0;
        if(entity==g_bomb_ent || (get_distance_f(eye,point)<1400.0 && line_to(point,eye,g_reflex))){
            g_bomb_ent=entity;
            return true;
        }
    }
    g_bomb_ent=0;
    return false;
}

bool:leader_point(CsTeams:team,Float:now,Float:goal[3])
{
    for(new id=1;id<=get_maxplayers();id++){
        if(!is_user_alive(id) || cs_get_user_team(id)!=team || get_user_userid(id)!=g_leader_userid) continue;
        new Float:point[3];pev(id,pev_origin,point);
        if(pev(id,pev_movetype)==MOVETYPE_WALK && (pev(id,pev_flags)&FL_ONGROUND)){
            if(g_anchor_valid && get_distance_f(point,g_anchor)>512.0) nav_reset();
            copy_point(g_anchor,point);
            g_anchor_at=now;g_anchor_valid=true;
        }
        if(!g_anchor_valid || now-g_anchor_at>2.0) return false;
        copy_point(goal,g_anchor);
        return true;
    }
    g_anchor_valid=false;
    return false;
}

bool:known_carrier(CsTeams:team,const Float:eye[3],Float:point[3])
{
    if(team!=CS_TEAM_T || user_has_weapon(g_reflex,CSW_C4)) return false;
    for(new id=1;id<=get_maxplayers();id++){
        if(id==g_reflex || !is_user_alive(id) || cs_get_user_team(id)!=team || !user_has_weapon(id,CSW_C4)) continue;
        if(pev(id,pev_movetype)!=MOVETYPE_WALK || !(pev(id,pev_flags)&FL_ONGROUND)) continue;
        eye_position(id,point);
        if(get_distance_f(eye,point)<1300.0 && line_to(point,eye,g_reflex)){
            pev(id,pev_origin,point);
            return true;
        }
    }
    return false;
}

bool:known_drop(const Float:eye[3],Float:point[3])
{
    new entity=0,model[48];
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","weaponbox"))>0){
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_backpack.mdl")) continue;
        pev(entity,pev_origin,point);point[2]+=36.0;
        if(get_distance_f(eye,point)<800.0 && line_to(point,eye,g_reflex)) return true;
    }
    return false;
}

bool:nearby_cover(const Float:origin[3],const Float:threat[3],Float:result[3])
{
    new trace=create_tr2(), Float:node_eye[3], Float:distance,Float:best=99999.0;
    for(new n=0;n<g_nav_count;n++){
        distance=get_distance_f(origin,g_nav_node[n]);
        if(distance<64.0 || distance>300.0 || distance>=best || !nav_walk(origin,g_nav_node[n],trace)) continue;
        copy_point(node_eye,g_nav_node[n]);node_eye[2]+=20.0;
        if(!line_to(node_eye,threat,g_contact)){
            best=distance;copy_point(result,g_nav_node[n]);
        }
    }
    free_tr2(trace);
    return best<99999.0;
}

bool:site_target(const Float:origin[3],Float:goal[3])
{
    new a=g_nav_site[0],b=g_nav_site[1];
    if(a<0 && b<0) return false;
    if(g_site_choice<0){
        if(a<0) g_site_choice=1;
        else if(b<0) g_site_choice=0;
        else g_site_choice=get_distance_f(origin,g_nav_node[b])<get_distance_f(origin,g_nav_node[a]) ? 1 : 0;
    }
    if(g_nav_site[g_site_choice]<0) return false;
    copy_point(goal,g_nav_node[g_nav_site[g_site_choice]]);
    return true;
}

tactical_goal(CsTeams:team,const Float:origin[3],const Float:eye[3],Float:now)
{
    select_contact(team,eye);
    g_move_speed=0.0;g_look_fixed=false;
    new Float:goal[3],clip,reserve;
    get_user_weapon(g_reflex,clip,reserve);
    if(g_contact && clip==0 && reserve>0 && !g_hold && nearby_cover(origin,g_last_detection,goal)){
        actor_reason("reload","reachable_cover");
        nav_motion(origin,goal,now,g_move_yaw,g_move_speed);
        return;
    }
    if(g_contact){actor_reason("engage","visible_enemy");return;}
    if(g_hold){actor_reason("hold","operator_order");return;}
    if(g_plant_observed && team==CS_TEAM_CT && known_bomb(eye,goal)){
        if(g_defuser>0 && g_defuser!=g_reflex && is_user_alive(g_defuser) && g_player_life[g_defuser]==g_defuser_life
            && get_ent_data(g_defuser,"CBasePlayer","m_bIsDefusing")){
            actor_reason("cover","teammate_defusing");
            g_look_fixed=true;copy_point(g_look_point,goal);
            return;
        }
        new Float:remaining=get_cvar_float("mp_c4timer")-(now-g_planted_at);
        if(remaining < (cs_get_user_defuse(g_reflex) ? 5.2 : 10.2)){
            actor_reason("cover","insufficient_defuse_time");
            return;
        }
        actor_reason("defuse","located_bomb");
        if(get_distance_f(eye,goal)>64.0){
            goal[2]+=12.0;
            if(!nav_motion(origin,goal,now,g_move_yaw,g_move_speed)) actor_reason("defuse","unreachable");
        }else{g_look_fixed=true;copy_point(g_look_point,goal);}
        return;
    }
    if(g_plant_observed && team==CS_TEAM_T && known_bomb(eye,goal)){
        actor_reason("cover","defend_planted_bomb");
        new Float:cover[3];
        if(nearby_cover(origin,goal,cover)) nav_motion(origin,cover,now,g_move_yaw,g_move_speed);
        g_look_fixed=true;copy_point(g_look_point,goal);
        return;
    }
    if(team==CS_TEAM_T && !g_plant_observed && !user_has_weapon(g_reflex,CSW_C4) && known_drop(eye,goal)){
        actor_reason("objective","seen_dropped_c4");
        nav_motion(origin,goal,now,g_move_yaw,g_move_speed);
        return;
    }
    if(g_roam && !g_plant_observed && known_carrier(team,eye,goal)){
        new Float:spacing=get_distance_f(origin,goal);
        if(spacing>155.0) g_following=true;
        else if(spacing<100.0) g_following=false;
        actor_reason("objective","escort_visible_carrier");
        if(g_following && !nav_motion(origin,goal,now,g_move_yaw,g_move_speed)) actor_reason("regroup","unreachable_carrier");
        return;
    }
    if(team==CS_TEAM_T && g_roam && !g_plant_observed && user_has_weapon(g_reflex,CSW_C4)
        && (cs_get_user_mapzones(g_reflex)&CS_MAPZONE_BOMBTARGET)){
        actor_reason("plant","inside_plant_zone");return;
    }
    if(!g_roam && leader_point(team,now,goal)){
        new Float:distance=get_distance_f(origin,goal);
        if(distance<100.0) g_following=false;
        if(distance>155.0) g_following=true;
        actor_reason("follow",g_following ? "reachable_anchor" : "spacing");
        if(g_following && !nav_motion(origin,goal,now,g_move_yaw,g_move_speed)) actor_reason("regroup","unreachable_anchor");
        return;
    }
    if(!g_roam){actor_reason("regroup","leader_unavailable");return;}
    actor_reason("objective",g_plant_observed ? "searching_sites" : "approach_site");
    if(site_target(origin,goal)){
        if(!nav_motion(origin,goal,now,g_move_yaw,g_move_speed)) actor_reason("objective","unreachable_site");
        else if(g_plant_observed && get_distance_f(origin,goal)<64.0) g_site_choice=1-g_site_choice;
    }
}

buy_actor(CsTeams:team,Float:now)
{
    if(g_buy_attempts>=4 || now<g_next_buy || !cs_get_user_buyzone(g_reflex)) return;
    new rifle=team==CS_TEAM_T ? CSW_AK47 : CSW_M4A1;
    if(!user_has_weapon(g_reflex,rifle)){
        amxclient_cmd(g_reflex,team==CS_TEAM_T ? "ak47" : "m4a1");
        if(user_has_weapon(g_reflex,rifle)){
            amxclient_cmd(g_reflex,"primammo");
            engclient_cmd(g_reflex,team==CS_TEAM_T ? "weapon_ak47" : "weapon_m4a1");
            server_print("Lobby Reflex rifle purchase confirmed");
        }
    }
    if(cs_get_user_armor(g_reflex)<100) amxclient_cmd(g_reflex,"vesthelm");
    if(team==CS_TEAM_CT && !cs_get_user_defuse(g_reflex)) amxclient_cmd(g_reflex,"defuser");
    g_buy_attempts++;g_next_buy=now+0.6;
}

switch_combat_weapon()
{
    if(user_has_weapon(g_reflex,CSW_AK47)) engclient_cmd(g_reflex,"weapon_ak47");
    else if(user_has_weapon(g_reflex,CSW_M4A1)) engclient_cmd(g_reflex,"weapon_m4a1");
    else if(user_has_weapon(g_reflex,CSW_USP)) engclient_cmd(g_reflex,"weapon_usp");
    else if(user_has_weapon(g_reflex,CSW_GLOCK18)) engclient_cmd(g_reflex,"weapon_glock18");
}

public lobby_tick()
{
    if(!owned_reflex() || !is_user_alive(g_reflex)) return;
    new CsTeams:team=cs_get_user_team(g_reflex);
    if(team!=CS_TEAM_CT && team!=CS_TEAM_T) return;
    new Float:now=get_gametime(),Float:dt=now-g_motor_at;
    if(g_motor_at==0.0 || dt<0.0){g_motor_at=now;return;}
    if(dt<0.010) return;
    g_motor_at=now;
    dt=floatmin(dt,0.05);
    buy_actor(team,now);
    if(g_frozen || !lobby_is_local()) return;
    new Float:origin[3],Float:eye[3],Float:target[3],Float:punch[3],Float:velocity[3],Float:angles[3];
    pev(g_reflex,pev_origin,origin);eye_position(g_reflex,eye);
    if(now>=g_tactical_at){
        tactical_goal(team,origin,eye,now);
        update_approach(origin,now);
        g_tactical_at=now+0.13;
        if(!g_travel_reported && get_distance_f(origin,g_spawn_origin)>160.0){
            g_travel_reported=true;server_print("Lobby Reflex patrol displacement exceeded 160 units");
        }
    }
    new buttons,clip,reserve,Float:desired_yaw=g_move_yaw,Float:desired_pitch=0.0;
    new weapon=get_user_weapon(g_reflex,clip,reserve);
    new active_item=get_ent_data_entity(g_reflex,"CBasePlayer","m_pActiveItem");
    if(pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon) clip=cs_get_weapon_ammo(active_item);
    else active_item=0;
    if(weapon!=g_last_weapon){g_last_weapon=weapon;g_burst=0;g_shot_at=now+0.16;}
    new bool:combat=false, bool:aim_eligible=false;
    new trace=create_tr2();
    if(known_enemy(g_contact,team) && get_user_userid(g_contact)==g_contact_userid
        && g_player_life[g_contact]==g_contact_life && now-g_detection_at<0.26){
        combat=visible_body(g_contact,eye,target,trace);
        aim_eligible=combat;
        if(combat && g_precision){
            new Float:head[3];
            aim_eligible=visible_head(g_contact,eye,head,trace);
            if(aim_eligible) copy_point(target,head);
        }
    }
    if(g_probe && g_contact){
        if(combat) g_probe_contact_ticks++;
        else g_probe_lost_contact++;
    }
    if(!combat && g_look_fixed) copy_point(target,g_look_point);
    if(combat || g_look_fixed){
        new Float:dx=target[0]-eye[0],Float:dy=target[1]-eye[1];
        new Float:horizontal=floatsqroot(dx*dx+dy*dy);
        if(horizontal>=8.0){
            desired_yaw=floatatan2(dy,dx,degrees);
            desired_pitch=floatclamp(-floatatan2(target[2]-eye[2],horizontal,degrees),-67.0,67.0);
            if(combat){
                pev(g_reflex,pev_punchangle,punch);
                desired_pitch-=punch[0];
                desired_yaw-=punch[1];
            }
        }
    }
    if(!combat && g_move_speed<=0.0 && !g_look_fixed){
        // A stopped actor scans gradually, keeping a stable view during navigation.
        desired_yaw=g_yaw+(g_roam ? 10.0 : 0.0);
    }
    g_yaw=turn_axis(g_yaw,desired_yaw,g_yaw_velocity,dt,330.0);
    g_yaw=angle_delta(g_yaw,0.0);
    g_pitch=floatclamp(turn_axis(g_pitch,desired_pitch,g_pitch_velocity,dt,250.0),-72.0,72.0);
    angles[0]=g_pitch;angles[1]=g_yaw;
    if(equal(g_goal,"plant") && !combat){
        if(weapon==CSW_C4) buttons|=IN_ATTACK;
        else engclient_cmd(g_reflex,"weapon_c4");
    }else if(equal(g_goal,"defuse") && g_look_fixed && !combat && floatabs(angle_delta(g_yaw,desired_yaw))<18.0){
        buttons|=IN_USE;
    }else if((weapon==CSW_C4 && (combat || g_plant_observed)) || (combat && weapon==CSW_KNIFE)) switch_combat_weapon();
    else if(weapon>0 && weapon!=CSW_KNIFE && clip==0 && reserve>0 && now>=g_reload_at){
        buttons|=IN_RELOAD;g_reload_at=now+0.55;
    }else if(combat && clip==0 && reserve==0 && weapon!=CSW_KNIFE){
        if(weapon!=CSW_USP && user_has_weapon(g_reflex,CSW_USP)) engclient_cmd(g_reflex,"weapon_usp");
        else if(weapon!=CSW_GLOCK18 && user_has_weapon(g_reflex,CSW_GLOCK18)) engclient_cmd(g_reflex,"weapon_glock18");
    }else if(combat && active_item && clip>0 && weapon!=CSW_KNIFE && now>=g_shot_at){
        if(g_probe) g_probe_ready_ticks++;
        pev(g_reflex,pev_velocity,velocity);
        if(aim_eligible && vector_length(velocity)<(g_precision ? 32.0 : 84.0)
            && floatabs(angle_delta(g_yaw,desired_yaw))<(g_precision ? 1.8 : 4.5)
            && floatabs(angle_delta(g_pitch,desired_pitch))<(g_precision ? 1.8 : 4.5)){
            new Float:actual[3],Float:direction[3],Float:line[3];
            actual[0]=angles[0]+punch[0];actual[1]=angles[1]+punch[1];
            engfunc(EngFunc_MakeVectors,actual);global_get(glb_v_forward,direction);
            for(new k=0;k<3;k++) line[k]=eye[k]+direction[k]*2300.0;
            if(visible_hit(g_contact,eye,line,trace,g_precision)) buttons|=IN_ATTACK;
        }
        if(g_probe && !(buttons&IN_ATTACK)) g_probe_aim_refused++;
    }
    free_tr2(trace);
    new Float:speed=g_move_speed, Float:motor_heading=g_move_yaw;
    if(combat && !equal(g_goal,"reload")){
        speed=0.0;
        pev(g_reflex,pev_velocity,velocity);
        new Float:ground_speed=floatsqroot(velocity[0]*velocity[0]+velocity[1]*velocity[1]);
        if(ground_speed>65.0 && (pev(g_reflex,pev_flags)&FL_ONGROUND)){
            motor_heading=floatatan2(-velocity[1],-velocity[0],degrees);
            speed=floatmin(ground_speed*0.8,175.0);
        }
    }
    new Float:delta=angle_delta(motor_heading,g_yaw);
    // Both paths use the owned fake client. Release GoldSrc's spawn-angle
    // correction before submitting the first view managed by this controller.
    if(pev(g_reflex,pev_fixangle)==1) set_pev(g_reflex,pev_fixangle,0);
    engfunc(EngFunc_RunPlayerMove,g_reflex,angles,floatcos(delta,degrees)*speed,
        -floatsin(delta,degrees)*speed,0.0,buttons,0,clamp(floatround(dt*1000.0),1,50));
    if((buttons&IN_ATTACK) && active_item && weapon!=CSW_C4){
        if(g_probe) g_probe_fire_requests++;
        new after=pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon ? cs_get_weapon_ammo(active_item) : -1;
        if(after>=0 && clip>after){
            g_clip_decrements+=clip-after;
            g_burst++;
            new bool:rifle=weapon==CSW_AK47 || weapon==CSW_M4A1;
            new Float:distance=get_distance_f(eye,target);
            if(g_precision || !rifle || distance>450.0 || g_burst>=2){
                g_shot_at=now+(g_precision ? 0.30 : 0.21);g_burst=0;
            }else g_shot_at=now+0.105;
        }
    }
}

// A damage notification is an event worth checking immediately. It never
// publishes the attacker's hidden coordinates or bypasses a current hit trace.
public actor_under_fire(victim,inflictor,attacker,Float:damage,damageType)
{
    if(victim!=g_reflex || !owned_reflex() || !is_user_alive(g_reflex) || attacker>get_maxplayers()
        || damage<=0.0 || !known_enemy(attacker,cs_get_user_team(g_reflex))) return;
    new trace=create_tr2(), Float:eye[3], Float:point[3];
    eye_position(g_reflex,eye);
    new bool:seen=visible_body(attacker,eye,point,trace);
    free_tr2(trace);
    if(!seen) return;
    new Float:now=get_gametime();
    if(g_contact!=attacker && g_probe) server_print("Lobby actor reacquired contact after verified damage");
    g_contact=attacker;
    g_contact_userid=get_user_userid(attacker);
    g_contact_life=g_player_life[attacker];
    g_detection_at=now;g_sensed_until=now+0.9;
    g_tactical_at=floatmax(g_tactical_at,now+0.20);
    g_visible_samples++;
    g_move_speed=0.0;
    actor_reason("engage","visible_damage_source");
    learning_cancel();
}

public actor_hit(victim,attacker,Float:damage,Float:direction[3],trace,damageType)
{
    if(attacker==g_reflex && owned_reflex() && damage>0.0 && known_enemy(victim,cs_get_user_team(g_reflex))){
        if(g_probe) g_probe_hits++;
        new head=get_tr2(trace,TR_iHitgroup)==HIT_HEAD;
        copy(g_last,charsmax(g_last),head ? "head_hit" : "hit");
        if(g_probe) server_print("Lobby actor trace round=%d life=%d hitgroup=%d",g_round,g_player_life[g_reflex],get_tr2(trace,TR_iHitgroup));
    }
}

public bomb_planting(planter)
{
    if(planter==g_reflex && owned_reflex()) copy(g_last,charsmax(g_last),"plant_started");
}
public bomb_planted(planter)
{
    g_plant_observed=true;g_planted_at=get_gametime();
    g_bomb_ent=0;g_site_choice=-1;
    copy(g_bomb,charsmax(g_bomb),"planted");
    if(planter==g_reflex && owned_reflex()){
        copy(g_last,charsmax(g_last),"plant_confirmed");
        new Float:eye[3],Float:point[3];
        eye_position(g_reflex,eye);known_bomb(eye,point);
    }
}
public bomb_defusing(defuser)
{
    if(defuser<1 || defuser>get_maxplayers()) return;
    g_defuser=defuser;g_defuser_life=g_player_life[defuser];
    copy(g_bomb,charsmax(g_bomb),"defusing");
    if(defuser==g_reflex && owned_reflex()) copy(g_last,charsmax(g_last),"defuse_started");
}
public bomb_defused(defuser)
{
    g_plant_observed=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"defused");
    if(defuser==g_reflex && owned_reflex()) copy(g_last,charsmax(g_last),"defuse_confirmed");
}
public bomb_explode(planter,defuser)
{
    g_plant_observed=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"exploded");
}
public actor_bomb_drop(){if(!g_plant_observed) copy(g_bomb,charsmax(g_bomb),"dropped");}
public actor_bomb_pickup(){if(!g_plant_observed) copy(g_bomb,charsmax(g_bomb),"carried");}
public actor_new_round()
{
    g_round++;
    g_frozen=true;g_plant_observed=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"unknown");
    reset_actor_life();
}
public actor_live_round(){g_frozen=false;}
public actor_death(id)
{
    if(id==g_reflex && owned_reflex()){
        if(g_probe) server_print("Lobby life ended: visible=%d rounds_executed=%d",g_visible_samples,g_clip_decrements);
        reset_actor_life();
        actor_reason("hold","actor_dead");
    }
}
