#include <fakemeta>
#include <csx>

#define LOBBY_VERSION "1.5"
#define PLAYER_LIMIT 32
#define DEFENSE_HISTORY_SIZE 4

new g_reflex, g_reflex_userid, g_leader_userid;
new g_player_life[PLAYER_LIMIT+1], g_round, bool:g_frozen=true;
new bool:g_hold, bool:g_roam, bool:g_precision, bool:g_manual_follow;
new Float:g_perception_at, Float:g_contact_at, Float:g_damage_at, Float:g_scan_until, Float:g_scan_yaw, Float:g_scan_ready;
new Float:g_leader_idle, Float:g_leader_sample[3], Float:g_trail[16][3];
new g_trail_next, g_trail_count, g_trail_userid, g_trail_life;
new Float:g_round_ready, Float:g_first_move, Float:g_first_discharge;
new Float:g_site_retry, g_site_failed[2], g_site_route_failures, Float:g_precision_lost_at;
new bool:g_site_in_progress;
new bool:g_site_search_exhausted;
new Float:g_site_failed_sound,Float:g_site_failed_detection;
new g_site_watch_id=-1, Float:g_site_watch_at, Float:g_site_watch_sample, Float:g_site_watch_origin[3];
new g_site_sweep=-1, Float:g_site_sweep_at, Float:g_site_sweep_yaw;
new g_camera_intent[12]="idle";
new Float:g_motor_at, Float:g_tactical_at, Float:g_shot_at, Float:g_reload_at;
new Float:g_yaw, Float:g_pitch, Float:g_yaw_velocity, Float:g_pitch_velocity;
new Float:g_move_yaw, Float:g_move_speed, Float:g_spawn_origin[3];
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
new g_bomb_ent, g_defuser, g_defuser_life, g_retake_trace;
new Float:g_bomb_point[3],Float:g_bomb_deadline,Float:g_escape_goal[3],Float:g_escape_until;
new Float:g_use_goal[3],Float:g_use_goal_until;
new bool:g_holding_defuse;
new Float:g_last_detection[3], Float:g_detection_at;
new Float:g_defense_position[3], Float:g_defense_lane[3], Float:g_defense_until;
new Float:g_defense_side[3], Float:g_defense_since;
new bool:g_defense_seen_lane, bool:g_defense_has_side, bool:g_defense_valid;
new Float:g_defense_best, Float:g_defense_progress, Float:g_defense_check_at;
new Float:g_defense_damage_at, Float:g_defense_audio_at;
new Float:g_defense_failed[DEFENSE_HISTORY_SIZE][3], Float:g_defense_failed_until[DEFENSE_HISTORY_SIZE];
new g_defense_failed_next;
new bool:g_own_plant;
new Float:g_plant_origin[3];
new bool:g_follow_view;
new Float:g_follow_yaw, Float:g_follow_direction, Float:g_follow_view_until;
new Float:g_next_jump, Float:g_jump_until, Float:g_jump_heading, Float:g_drop_retry;
new Float:g_drop_start, Float:g_drop_best;
new g_drop_leg;
new Float:g_drop_seen_at, Float:g_drop_seen[3], Float:g_drop_takeoff[3], Float:g_drop_plan_at;
new bool:g_drop_has_takeoff;

#include "reflexcore_lobby_learning.inc"

new Float:g_episode_start, Float:g_episode_distance, Float:g_episode_goal[3], Float:g_episode_last_at;
new Float:g_episode_origin[3], Float:g_episode_stationary, Float:g_episode_retry;
new g_episode_hp, g_episode_last_hp, g_episode_stall, g_episode_out, g_episode_pending[5];
new bool:g_episode_contact;

#include "reflexcore_lobby_navigation.inc"
#include "reflexcore_lobby_senses.inc"

finish_approach(reason, const Float:origin[3], Float:now)
{
    if(!g_lr_in_flight) return;
    if(learning_mode()==LEARN_OFF) reason=lr_mode_disabled;
    new elapsed=clamp(floatround((now-g_episode_start)*1000.0),1,LEARN_HORIZON);
    new Float:distance=get_distance_f(origin,g_episode_goal);
    new progress=clamp(floatround((g_episode_distance-distance)/g_episode_distance*10000.0),0,10000);
    if(owned_reflex()) g_episode_last_hp=max(0,get_user_health(g_reflex));
    learning_end_v2(reason,elapsed,progress,min(elapsed,g_episode_stall),
        clamp(g_episode_hp-g_episode_last_hp,0,100),g_episode_out);
    // Keep repeated plans for the same location from turning a stall into a sample stream.
    g_episode_retry=now+0.9;
}

start_approach(const Float:origin[3], const Float:goal[3], Float:now,
    zone, primary, alternate, travel, alternate_travel)
{
    if(g_probe || practice_round() || learning_mode()==LEARN_OFF) return;
    new Float:distance=get_distance_f(origin,goal);
    if(!zone || distance<80.0){learning_count(lr_ineligible);return;}
    if(g_lr_in_flight) return;
    if(now<g_episode_retry){learning_count(lr_cooldown);return;}
    if(!learning_begin_v2(g_round,g_player_life[g_reflex],g_reflex_userid,_:cs_get_user_team(g_reflex),
        zone,primary,alternate,travel,alternate_travel)) return;
    g_episode_start=g_episode_last_at=g_episode_stationary=now;
    g_episode_distance=distance;
    g_episode_hp=g_episode_last_hp=get_user_health(g_reflex);
    g_episode_pending[0]=g_episode_stall=g_episode_out=0;
    g_episode_contact=false;
    copy_point(g_episode_goal,goal);
    copy_point(g_episode_origin,origin);
}

update_approach(const Float:origin[3],Float:now)
{
    if(!g_lr_in_flight) return;
    if(g_contact) g_episode_contact=true;
    g_episode_last_hp=max(0,get_user_health(g_reflex));
    if(g_frozen || (!equal(g_goal,"objective") && !g_episode_contact && !equal(g_goal,"plant"))){
        finish_approach(lr_goal_changed,origin,now);
        return;
    }
    new Float:dt=floatmin(now-g_episode_last_at,0.25);
    if(g_episode_contact || g_hold || get_distance_f(origin,g_episode_origin)>=8.0){
        g_episode_stationary=now;
        copy_point(g_episode_origin,origin);
    }else if(now-g_episode_stationary>=0.65 && dt>0.0) g_episode_stall+=floatround(dt*1000.0);
    g_episode_last_at=now;
    if(get_distance_f(origin,g_episode_goal)<=35.0) finish_approach(lr_reached,origin,now);
    else if(now-g_episode_start>=7.85) finish_approach(g_episode_contact ? lr_contact : lr_horizon,origin,now);
}

cancel_approach(reason)
{
    if(!g_lr_in_flight) return;
    new Float:origin[3];
    copy_point(origin,g_episode_origin);
    if(owned_reflex()) pev(g_reflex,pev_origin,origin);
    finish_approach(reason,origin,get_gametime());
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
    reset_actor_senses();
    g_next_jump=g_jump_until=g_drop_retry=g_drop_start=0.0;
    reset_defense();
    g_own_plant=g_follow_view=false;
    g_follow_view_until=0.0;
    g_drop_seen_at=g_drop_plan_at=0.0;g_drop_has_takeoff=false;g_drop_leg=0;
    g_escape_until=g_use_goal_until=0.0;g_holding_defuse=false;
    g_bomb_ent=0;
    cancel_approach(lr_life_ended);
    g_episode_retry=0.0;
    nav_reset();
    g_tactical_at=g_motor_at=g_shot_at=g_reload_at=g_next_buy=0.0;
    g_perception_at=g_contact_at=g_damage_at=g_scan_until=g_scan_ready=0.0;
    g_first_move=g_first_discharge=g_site_retry=g_precision_lost_at=0.0;
    g_site_failed[0]=g_site_failed[1]=g_site_route_failures=0;
    g_site_in_progress=g_site_search_exhausted=false;
    g_site_failed_sound=g_site_failed_detection=0.0;
    g_site_sweep=-1;
    g_site_watch_id=-1;
    g_leader_idle=0.0;
    g_trail_next=g_trail_count=g_trail_userid=g_trail_life=0;
    copy(g_camera_intent,charsmax(g_camera_intent),"idle");
    g_yaw_velocity=g_pitch_velocity=g_move_speed=g_anchor_at=0.0;
    g_contact=g_contact_userid=g_contact_life=g_last_weapon=0;
    g_buy_attempts=g_burst=g_visible_samples=g_clip_decrements=g_cell_transitions=0;
    g_probe_contact_ticks=g_probe_ready_ticks=g_probe_fire_requests=0;
    g_probe_lost_contact=g_probe_aim_refused=g_probe_hits=0;
    g_following=g_anchor_valid=g_travel_reported=g_look_fixed=false;
    g_site_choice=-1;
    g_detection_at=0.0;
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

create_lobby_player(const name[],team)
{
    if (get_playersnum(1) >= get_maxplayers()) return 0;
    new reject[128],bot=engfunc(EngFunc_CreateFakeClient,name);
    if(bot<=0) return 0;
    engfunc(EngFunc_FreeEntPrivateData,bot);
    dllfunc(MetaFunc_CallGameEntity,"player",bot);
    if(!dllfunc(DLLFunc_ClientConnect,bot,name,"127.0.0.1",reject)){
        new userid=get_user_userid(bot);
        if(userid>0) server_cmd("kick #%d",userid);
        return 0;
    }
    dllfunc(DLLFunc_ClientPutInServer,bot);
    set_pev(bot,pev_flags,pev(bot,pev_flags)|FL_FAKECLIENT|FL_CLIENT);
    new Float:angles[3],value[2];
    num_to_str(team,value,charsmax(value));
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=4;i++)
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
    engclient_cmd(bot,"jointeam",value);
    engclient_cmd(bot,"joinclass","1");
    for(new i=0;i<4 && get_ent_data(bot,"CBasePlayer","m_iJoiningState")!=0;i++)
        engfunc(EngFunc_RunPlayerMove,bot,angles,0.0,0.0,0.0,0,0,1);
    if(_:cs_get_user_team(bot)==team) return bot;
    if(get_user_userid(bot)>0) server_cmd("kick #%d",get_user_userid(bot));
    return 0;
}

bool:join_reflex(team,leader)
{
    new bot=create_lobby_player("ReflexCore",team);
    if (!bot) return false;
    g_reflex=bot;
    g_reflex_userid=get_user_userid(bot);
    g_leader_userid=leader;
    g_hold=g_roam=g_manual_follow=false;
    reset_actor_life();
    return true;
}

Float:angle_delta(Float:value,Float:current)
{
    new Float:delta=value-current;
    while(delta>180.0) delta-=360.0;
    while(delta< -180.0) delta+=360.0;
    return delta;
}

Float:turn_axis(Float:current,Float:desired,&Float:velocity,Float:dt,Float:limit,Float:acceleration=1100.0,Float:gain=10.0)
{
    new Float:delta=angle_delta(desired,current);
    new Float:goal=floatclamp(delta*gain,-limit,limit),Float:step=acceleration*dt;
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

bool:visible_hit(id,const Float:eye[3],const Float:point[3],trace,bool:head,actor=0)
{
    engfunc(EngFunc_TraceLine,eye,point,DONT_IGNORE_MONSTERS,actor ? actor : g_reflex,trace);
    return get_tr2(trace,TR_pHit)==id && (!head || get_tr2(trace,TR_iHitgroup)==HIT_HEAD);
}

bool:visible_body(id,const Float:eye[3],Float:point[3],trace,actor=0)
{
    pev(id,pev_origin,point);
    point[2]+=12.0;
    if(visible_hit(id,eye,point,trace,false,actor)) return true;
    eye_position(id,point);
    return visible_hit(id,eye,point,trace,false,actor);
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

bool:known_enemy(id,CsTeams:team,actor=0)
{
    if(id<1 || id>get_maxplayers() || id==(actor ? actor : g_reflex) || !is_user_alive(id)) return false;
    new CsTeams:other=cs_get_user_team(id);
    return (other==CS_TEAM_T || other==CS_TEAM_CT) && other!=team;
}

select_contact(CsTeams:team,const Float:eye[3])
{
    new trace=create_tr2(), Float:point[3], Float:best=99999.0, selected;
    new bool:retained=false;
    for(new id=1;id<=get_maxplayers();id++){
        if(!known_enemy(id,team)) continue;
        pev(id,pev_origin,point);
        new Float:dist=get_distance_f(eye,point);
        new bool:previous=id==g_contact && get_user_userid(id)==g_contact_userid && g_player_life[id]==g_contact_life;
        if(dist>2048.0) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,g_yaw))>(previous ? 105.0 : 80.0)) continue;
        if(!visible_body(id,eye,point,trace)) continue;
        new Float:score=dist*(previous ? 0.60 : 1.0);
        if(score<best){
            best=score;selected=id;
            retained=previous;
            copy_point(g_last_detection,point);
        }
    }
    free_tr2(trace);
    if(selected){
        g_contact_userid=get_user_userid(selected);
        g_contact_life=g_player_life[selected];
        g_detection_at=get_gametime();
        remember_cue(cue_seen,bearing(eye,g_last_detection),g_detection_at);
        copy_point(g_glance_eye,eye);
        g_visible_samples++;
    }
    // A surviving slot can belong to a different userid or a new life.
    // Use the identity that won the visibility check before overwriting it.
    if(selected ? !retained : g_contact!=0){
        g_burst=0;
        g_precision_lost_at=0.0;
        if(selected){
            new Float:now=get_gametime();
            g_contact_at=now;
            g_first_discharge=0.0;
            g_shot_at=floatmax(g_shot_at,now+(g_precision ? 0.075 : 0.035));
            g_tactical_at=0.0;
            if(g_probe) server_print("Lobby actor acquired visible contact round=%d life=%d",g_round,g_player_life[g_reflex]);
        } else {
            g_contact_at=0.0;
            g_tactical_at=0.0;
            if(g_plant_observed){
                // Resume the defensive intent after combat. Time spent
                // engaging does not count as a stationary route failure.
                g_defense_until=0.0;
                g_defense_progress=get_gametime();
            }
        }
    }
    g_contact=selected;
}

bool:line_to(const Float:point[3],const Float:eye[3],actor)
{
    new trace=create_tr2(),Float:f;
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,actor,trace);
    get_tr2(trace,TR_flFraction,f);
    new bool:clear=f>=0.985 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid);
    free_tr2(trace);
    return clear;
}

bool:known_bomb(const Float:eye[3],Float:point[3])
{
    if(!g_plant_observed) return false;
    new entity=0,model[48],classname[16];
    if(g_bomb_ent && pev_valid(g_bomb_ent)==2){
        pev(g_bomb_ent,pev_classname,classname,charsmax(classname));
        pev(g_bomb_ent,pev_model,model,charsmax(model));
        if(equal(classname,"grenade") && equal(model,"models/w_c4.mdl")){
            // This planted charge has already been seen in this life. Keep
            // the observed position while routing around walls or away from it.
            copy_point(point,g_bomb_point);
            return true;
        }
    }
    if(g_bomb_ent){
        g_bomb_ent=0;
        g_use_goal_until=0.0;
    }
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","grenade"))>0){
        if(pev_valid(entity)!=2) continue;
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_c4.mdl")) continue;
        pev(entity,pev_origin,point);point[2]+=4.0;
        if(get_distance_f(eye,point)>=1400.0) continue;
        if(nav_plane_distance(eye,point)>=48.0 &&
            floatabs(angle_delta(g_yaw,floatatan2(point[1]-eye[1],point[0]-eye[0],degrees)))>85.0) continue;
        new trace=create_tr2(),bool:seen=visible_drop_point(entity,eye,point,trace);free_tr2(trace);
        if(seen){
            g_use_goal_until=0.0;
            g_bomb_ent=entity;copy_point(g_bomb_point,point);
            new Float:deadline=cs_get_c4_explode_time(entity);
            if(deadline>=g_planted_at && deadline<=g_planted_at+600.0) g_bomb_deadline=deadline;
            new Float:origin[3];pev(g_reflex,pev_origin,origin);
            trace_retake("c4_first_seen",origin);
            return true;
        }
    }
    return false;
}

bool:defuse_position(const Float:origin[3],const Float:bomb[3],Float:now,Float:goal[3])
{
    if(now<g_use_goal_until){copy_point(goal,g_use_goal);return true;}
    new trace=create_tr2(),Float:best=999999.0,Float:top[3],Float:down[3],Float:p[3],Float:eye[3],Float:f,Float:normal[3];
    new Float:rejected[3];copy_point(rejected,g_use_goal);
    for(new n=0;n<8;n++){
        copy_point(top,bomb);top[2]+=54.0;
        top[0]+=28.0*floatcos(float(n*45),degrees);top[1]+=28.0*floatsin(float(n*45),degrees);
        copy_point(down,top);down[2]-=80.0;
        engfunc(EngFunc_TraceHull,top,down,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
        get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecPlaneNormal,normal);
        if(f>=1.0 || normal[2]<0.7 || get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid)) continue;
        get_tr2(trace,TR_vecEndPos,p);p[2]+=0.5;
        copy_point(eye,p);eye[2]+=17.0;
        new Float:d=get_distance_f(origin,p);
        if(get_distance_f(eye,bomb)>62.0 || !visible_drop_point(g_bomb_ent,eye,bomb,trace)) continue;
        if(g_use_goal_until<0.0 && now< -g_use_goal_until && get_distance_f(rejected,p)<6.0) continue;
        // Prefer a short unobstructed approach. The graph can still route to a
        // valid Use position on the far side of a crate.
        new Float:score=d+(nav_walk(origin,p,trace) ? 0.0 : 512.0);
        if(score>=best) continue;
        best=score;copy_point(goal,p);
    }
    free_tr2(trace);
    if(best>=999999.0) return false;
    copy_point(g_use_goal,goal);g_use_goal_until=now+1.5;
    return true;
}

Float:defuse_travel(const Float:origin[3],const Float:goal[3])
{
    if(!g_nav_active || g_nav_direct || !g_nav_cursor || get_distance_f(goal,g_nav_dest)>8.0)
        return get_distance_f(origin,goal);
    new Float:d=get_distance_f(origin,g_nav_node[g_nav_path[g_nav_cursor-1]]);
    for(new i=g_nav_cursor-1;i>0;i--) d+=get_distance_f(g_nav_node[g_nav_path[i]],g_nav_node[g_nav_path[i-1]]);
    return d+get_distance_f(g_nav_node[g_nav_path[0]],goal);
}

retreat_from_bomb(const Float:origin[3],const Float:bomb[3],Float:now)
{
    actor_reason("regroup","leave_blast_area");
    if(now>=g_escape_until || nav_at(origin,g_escape_goal,24.0)){
        new trace=create_tr2(),Float:best=get_distance_f(origin,bomb)+24.0,chosen=NAV_NONE;
        for(new n=0;n<g_nav_count;n++){
            new Float:d=get_distance_f(g_nav_node[n],bomb);
            if(d<=best || !nav_walk(origin,g_nav_node[n],trace)) continue;
            best=d;chosen=n;
        }
        free_tr2(trace);
        if(chosen==NAV_NONE){actor_reason("regroup","no_reachable_exit");return;}
        copy_point(g_escape_goal,g_nav_node[chosen]);g_escape_until=now+1.5;
    }
    if(!nav_motion(origin,g_escape_goal,now,g_move_yaw,g_move_speed,18.0)) g_escape_until=0.0;
}

bool:leader_support(id,Float:point[3])
{
    if(pev(id,pev_flags)&FL_ONGROUND) return true;
    new trace=create_tr2(), Float:floor[3],Float:normal[3],Float:f;
    copy_point(floor,point);floor[2]-=104.0;
    engfunc(EngFunc_TraceHull,point,floor,IGNORE_MONSTERS,HULL_HUMAN,id,trace);
    get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecPlaneNormal,normal);
    new bool:supported=f<1.0 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid) && normal[2]>=0.7;
    if(supported){get_tr2(trace,TR_vecEndPos,point);point[2]+=0.5;}
    free_tr2(trace);
    return supported;
}

// An explicit follow/regroup order shares one rendezvous point. Subsequent
// movement updates require sight of the same living teammate.
share_rally_point()
{
    if(!owned_reflex() || !g_leader_userid) return;
    new CsTeams:team=cs_get_user_team(g_reflex);
    for(new id=1;id<=get_maxplayers();id++){
        if(!is_user_alive(id) || get_user_userid(id)!=g_leader_userid || cs_get_user_team(id)!=team ||
            !local_player(id) || spectator_client(id) || pev(id,pev_movetype)!=MOVETYPE_WALK) continue;
        new Float:point[3];pev(id,pev_origin,point);
        if(!leader_support(id,point)) return;
        if(g_trail_userid!=g_leader_userid || g_trail_life!=g_player_life[id]) g_trail_next=g_trail_count=0;
        g_trail_userid=g_leader_userid;g_trail_life=g_player_life[id];
        copy_point(g_anchor,point);g_anchor_at=get_gametime();g_anchor_valid=true;
        return;
    }
}

bool:leader_point(CsTeams:team,Float:now,Float:goal[3])
{
    for(new id=1;id<=get_maxplayers();id++){
        if(!is_user_alive(id) || cs_get_user_team(id)!=team || get_user_userid(id)!=g_leader_userid) continue;
        if(pev(id,pev_movetype)!=MOVETYPE_WALK) break;
        if(g_trail_userid!=g_leader_userid || g_trail_life!=g_player_life[id]){
            g_anchor_valid=false;
            g_trail_count=0;
        }
        new Float:point[3],Float:eye[3];pev(id,pev_origin,point);eye_position(g_reflex,eye);
        new bool:seen=line_to(point,eye,g_reflex) && get_distance_f(point,eye)<=1600.0;
        if(seen) seen=leader_support(id,point);
        if(seen){
            remember_cue(cue_ally,bearing(eye,point),now);
            if(g_anchor_valid && get_distance_f(point,g_anchor)>512.0) nav_reset();
            if(g_trail_userid!=g_leader_userid || g_trail_life!=g_player_life[id] ||
                (g_anchor_valid && get_distance_f(point,g_anchor)>512.0)){
                g_trail_next=g_trail_count=0;
                g_trail_userid=g_leader_userid;g_trail_life=g_player_life[id];
                g_leader_idle=now;
                copy_point(g_leader_sample,point);
            }
            if(get_distance_f(point,g_leader_sample)>=45.0){
                g_leader_idle=now;
                copy_point(g_leader_sample,point);
            }
            new last=(g_trail_next+15)%16;
            if(!g_trail_count || get_distance_f(g_trail[last],point)>48.0){
                copy_point(g_trail[g_trail_next],point);
                g_trail_next=(g_trail_next+1)%16;
                g_trail_count=min(g_trail_count+1,16);
            }
            copy_point(g_anchor,point);
            g_anchor_at=now;g_anchor_valid=true;
        }
        if(!g_anchor_valid || now-g_anchor_at>(g_manual_follow ? 24.0 : 6.0)) return false;
        copy_point(goal,g_anchor);
        return true;
    }
    g_anchor_valid=false;
    g_trail_count=0;
    return false;
}

bool:rejoin_trail(const Float:origin[3])
{
    new trace=create_tr2(), bool:reachable=false;
    for(new n=1;n<=g_trail_count;n++){
        new index=(g_trail_next+16-n)%16;
        new Float:d=get_distance_f(origin,g_trail[index]);
        if(d<=32.0 || d>352.0 || !nav_walk(origin,g_trail[index],trace)) continue;
        g_move_yaw=floatatan2(g_trail[index][1]-origin[1],g_trail[index][0]-origin[0],degrees);
        g_move_speed=180.0;
        reachable=true;
        break;
    }
    free_tr2(trace);
    return reachable;
}

select_follow_view(const Float:eye[3],Float:now)
{
    if(g_follow_view_until>now && floatabs(angle_delta(g_move_yaw,g_follow_direction))<35.0) return;
    new trace=create_tr2(), Float:point[3], Float:selected=g_move_yaw, Float:best=-999.0;
    new Float:lead_yaw=floatatan2(g_anchor[1]-eye[1],g_anchor[0]-eye[0],degrees);
    static const Float:offset[]={0.0,30.0,-30.0};
    for(new n=0;n<sizeof offset;n++){
        new Float:yaw=g_move_yaw+offset[n], Float:fraction;
        copy_point(point,eye);
        point[0]+=216.0*floatcos(yaw,degrees);
        point[1]+=216.0*floatsin(yaw,degrees);
        engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,g_reflex,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid)) continue;
        new Float:score=216.0*fraction-(n==0 ? 0.0 : 15.0);
        if(g_anchor_valid && floatabs(angle_delta(yaw,lead_yaw))<17.0 && nav_plane_distance(g_anchor,eye)<380.0)
            score-=60.0;
        if(g_follow_view_until>0.0 && floatabs(angle_delta(yaw,g_follow_yaw))<15.0) score+=12.0;
        if(score<=best) continue;
        best=score;
        selected=yaw;
    }
    free_tr2(trace);
    g_follow_yaw=selected;
    g_follow_direction=g_move_yaw;
    g_follow_view_until=now+0.65;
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

bool:visible_drop_point(entity,const Float:eye[3],const Float:point[3],trace)
{
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,g_reflex,trace);
    new Float:f;get_tr2(trace,TR_flFraction,f);
    return !get_tr2(trace,TR_StartSolid) && (f==1.0 || get_tr2(trace,TR_pHit)==entity);
}

bool:known_drop(const Float:eye[3],Float:point[3])
{
    new entity=0,model[48];
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","weaponbox"))>0){
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_backpack.mdl")) continue;
        pev(entity,pev_origin,point);
        if(get_distance_f(eye,point)>=800.0) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,g_yaw))>80.0) continue;
        new Float:low[3],Float:high[3],Float:center[3];
        pev(entity,pev_absmin,low);pev(entity,pev_absmax,high);
        for(new k=0;k<3;k++) center[k]=(low[k]+high[k])*0.5;
        new trace=create_tr2();
        new bool:seen=visible_drop_point(entity,eye,center,trace) || visible_drop_point(entity,eye,point,trace);
        free_tr2(trace);
        if(seen) return true;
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

defense_rear_cover(const bool:wall[8],heading)
{
    new rear=(heading+4)%8;
    return (wall[rear] ? 180 : 0)+(wall[(rear+1)%8] ? 48 : 0)+(wall[(rear+7)%8] ? 48 : 0);
}

defense_local_sectors(const bool:wall[8],&primary,&secondary)
{
    new bestCover=-1;
    primary=secondary=-1;
    for(new sector=0;sector<8;sector++){
        if(wall[sector]) continue;
        new cover=defense_rear_cover(wall,sector);
        if(cover<=bestCover) continue;
        bestCover=cover;primary=sector;
    }
    if(primary<0) return bestCover;
    new bestGap=1;
    for(new sector=0;sector<8;sector++){
        if(wall[sector]) continue;
        new gap=sector>primary ? sector-primary : primary-sector;
        if(gap>4) gap=8-gap;
        if(gap<=bestGap) continue;
        bestGap=gap;secondary=sector;
    }
    return bestCover;
}

defense_sector_point(Float:point[3],const Float:eye[3],sector)
{
    copy_point(point,eye);
    point[0]+=88.0*floatcos(float(sector*45),degrees);
    point[1]+=88.0*floatsin(float(sector*45),degrees);
}

reset_defense()
{
    g_defense_valid=g_defense_seen_lane=g_defense_has_side=false;
    g_defense_until=g_defense_since=g_defense_progress=g_defense_check_at=0.0;
    g_defense_damage_at=g_defense_audio_at=0.0;
    g_defense_failed_next=0;
    for(new n=0;n<DEFENSE_HISTORY_SIZE;n++) g_defense_failed_until[n]=0.0;
}

remember_defense_failure(const Float:point[3],Float:now)
{
    new slot=g_defense_failed_next;
    for(new n=0;n<DEFENSE_HISTORY_SIZE;n++){
        if(now<g_defense_failed_until[n] && nav_at(point,g_defense_failed[n],48.0)){
            slot=n;
            break;
        }
    }
    copy_point(g_defense_failed[slot],point);
    g_defense_failed_until[slot]=now+12.0;
    if(slot==g_defense_failed_next) g_defense_failed_next=(slot+1)%DEFENSE_HISTORY_SIZE;
}

Float:defense_failure_cost(const Float:point[3],Float:now)
{
    new Float:cost=0.0;
    for(new n=0;n<DEFENSE_HISTORY_SIZE;n++){
        if(now>=g_defense_failed_until[n] || !nav_at(point,g_defense_failed[n],48.0)) continue;
        cost=floatmax(cost,210.0*(g_defense_failed_until[n]-now)/12.0);
    }
    return cost;
}

bool:stand_below(const Float:top[3],Float:depth,Float:point[3],trace)
{
    new Float:bottom[3],Float:normal[3],Float:f;
    copy_point(bottom,top);
    bottom[2]-=depth;
    engfunc(EngFunc_TraceHull,top,bottom,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    get_tr2(trace,TR_flFraction,f);
    get_tr2(trace,TR_vecPlaneNormal,normal);
    if(f>=1.0 || normal[2]<0.7 || get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid)) return false;
    get_tr2(trace,TR_vecEndPos,point);
    point[2]+=0.5;
    return true;
}

bool:defense_open_sector(const Float:eye[3],sector,trace)
{
    new Float:walk[3],Float:point[3];
    defense_sector_point(point,eye,sector);
    if(!line_to(point,eye,g_reflex) || !stand_below(point,84.0,walk,trace)) return false;
    // Keep eyes on an accessible corridor even where the graph lacks a node.
    return floatabs(walk[2]+18.0-eye[2])<=52.0;
}

Float:defense_bias(const Float:point[3],const Float:origin[3],Float:now)
{
    new Float:cost=defense_failure_cost(point,now)+0.32*get_distance_f(point,origin);
    if(g_anchor_valid && now-g_anchor_at<1.0 && nav_at(point,g_anchor,48.0)) cost+=40.0;
    // Keep the current position when a replacement is only marginally better.
    if(g_defense_valid && nav_at(point,g_defense_position,28.0)) cost-=26.0;
    return cost;
}

plan_defense(const Float:origin[3],const Float:objective[3],Float:now)
{
    new trace=create_tr2(), Float:eye[3], Float:point[3], Float:best=-99999.0;
    new bool:recent=g_detection_at>0.0 && now-g_detection_at<1.2;
    new bool:heard=g_audio_at>0.0 && g_audio_kind==cue_shot && now-g_audio_at<1.0;
    new Float:positions[9][3], Float:near[4], bool:filled[9];
    new Float:chosen[3],Float:lane_point[3];
    new bool:seen_lane;
    copy_point(positions[0],origin);
    // Never select airborne origins as stationary cover.
    filled[0]=(pev(g_reflex,pev_flags)&FL_ONGROUND)!=0;
    for(new n=0;n<g_nav_count;n++){
        new Float:d=get_distance_f(origin,g_nav_node[n]);
        new quadrant=(g_nav_node[n][0]>=origin[0] ? 1 : 0)+(g_nav_node[n][1]>=origin[1] ? 2 : 0);
        if(d<48.0 || d>256.0 || get_distance_f(objective,g_nav_node[n])>320.0 ||
            (filled[1+quadrant] && d>=near[quadrant]) || !nav_walk(origin,g_nav_node[n],trace)) continue;
        filled[1+quadrant]=true;
        near[quadrant]=d;
        copy_point(positions[1+quadrant],g_nav_node[n]);
    }
    // Sample bounded offsets from the observed objective, without requiring
    // extra hard-coded defensive locations in the map.
    for(new s=0;s<4;s++){
        new Float:top[3];
        copy_point(top,objective);
        top[0]+=112.0*floatcos(float(s*90),degrees);
        top[1]+=112.0*floatsin(float(s*90),degrees);
        top[2]+=72.0;
        filled[5+s]=stand_below(top,140.0,positions[5+s],trace) && nav_walk(origin,positions[5+s],trace);
    }
    for(new k=0;k<sizeof positions;k++){
        if(!filled[k]) continue;
        new Float:pos[3], bool:wall[8];
        copy_point(pos,positions[k]);
        copy_point(eye,pos);
        eye[2]+=18.0;
        for(new s=0;s<8;s++){
            defense_sector_point(point,eye,s);
            wall[s]=!line_to(point,eye,g_reflex);
        }
        new Float:penalty=defense_bias(pos,origin,now);
        new Float:seenDistance=nav_plane_distance(pos,g_last_detection);
        for(new candidate=0;candidate<g_nav_count+8;candidate++){
            new Float:span;
            if(candidate<g_nav_count){
                copy_point(point,g_nav_node[candidate]);
                point[2]+=18.0;
                span=nav_plane_distance(pos,point);
                if(span<112.0 || span>550.0 || get_distance_f(objective,point)<106.0) continue;
            }else{
                new direction=candidate-g_nav_count;
                if(wall[direction] || !defense_open_sector(eye,direction,trace)) continue;
                defense_sector_point(point,eye,direction);
                span=88.0;
                if(nav_plane_distance(objective,point)<78.0) continue;
            }
            new sector=bearing(pos,point);
            new Float:score=0.53*floatmin(span,350.0)+float(defense_rear_cover(wall,sector))-penalty;
            new bool:aligned=false;
            if(recent && seenDistance>=8.0){
                new Float:cosine=((g_last_detection[0]-pos[0])*(point[0]-pos[0])+
                    (g_last_detection[1]-pos[1])*(point[1]-pos[1]))/(seenDistance*span);
                aligned=cosine>=0.707107;
                if(aligned) score+=88.0;
            }else if(heard && floatabs(angle_delta(float(sector)*45.0,g_audio_yaw))<=45.0){
                score+=45.0;
            }
            if(score<=best || !line_to(point,eye,g_reflex)) continue;
            best=score;
            copy_point(chosen,pos);
            copy_point(lane_point,point);
            seen_lane=aligned;
        }
    }

    new bool:found=best> -99999.0;
    if(found){
        if(!g_defense_valid || !nav_at(chosen,g_defense_position,24.0)){
            g_defense_since=now;
            g_defense_progress=now;
            g_defense_best=get_distance_f(origin,chosen);
            trace_tactic("defense_position",origin,chosen);
        }
        copy_point(g_defense_position,chosen);
        copy_point(g_defense_lane,lane_point);
        g_defense_has_side=false;
        copy_point(eye,g_defense_position);
        eye[2]+=18.0;
        new primary=bearing(eye,g_defense_lane);
        new Float:sideScore=0.0;
        for(new lane=0;lane<g_nav_count;lane++){
            copy_point(point,g_nav_node[lane]);
            point[2]+=18.0;
            new gap=abs(bearing(eye,point)-primary);
            gap=min(gap,8-gap);
            new Float:span=nav_plane_distance(eye,point);
            if(span<108.0 || span>460.0 || gap<2 || gap>3 || span<=sideScore || !line_to(point,eye,g_reflex)) continue;
            sideScore=span;
            g_defense_has_side=true;
            copy_point(g_defense_side,point);
        }
        if(!g_defense_has_side){
            new bool:blocked[8],first,second;
            for(new direction=0;direction<8;direction++)
                blocked[direction]=!defense_open_sector(eye,direction,trace);
            defense_local_sectors(blocked,first,second);
            if(first>=0 && floatabs(angle_delta(float(first)*45.0,float(primary)*45.0))>=90.0)
                second=first;
            if(second>=0 && floatabs(angle_delta(float(second)*45.0,float(primary)*45.0))>=90.0 &&
                floatabs(angle_delta(float(second)*45.0,float(primary)*45.0))<180.0){
                defense_sector_point(g_defense_side,eye,second);
                g_defense_has_side=true;
            }
        }
    }
    free_tr2(trace);
    g_defense_valid=found;
    g_defense_seen_lane=seen_lane;
    g_defense_audio_at=g_audio_at;
    g_defense_damage_at=g_damage_at;
    g_defense_until=now+(found ? 4.0 : 0.7);
}

defend_site(const Float:origin[3],const Float:objective[3],Float:now)
{
    new bool:planted=g_plant_observed && cs_get_user_team(g_reflex)==CS_TEAM_T;
    if(g_defense_valid){
        if(!nav_at(origin,g_defense_position,22.0)){
            new Float:remaining=get_distance_f(origin,g_defense_position);
            if(remaining+10.0<g_defense_best){
                g_defense_progress=now;
                g_defense_best=remaining;
            }
            if(now-g_defense_progress>=2.8){
                trace_tactic("defense_stalled",origin,g_defense_position);
                remember_defense_failure(g_defense_position,now);
                g_defense_valid=false;
                g_defense_until=now;
            }
        }else{
            // A covered hold remains valuable only while a relevant lane is
            // still open. Dynamic obstacles can change between plan and arrival.
            g_defense_progress=now;
            new Float:eye[3];
            eye_position(g_reflex,eye);
            if(now>=g_defense_check_at){
                g_defense_check_at=now+0.45;
                if(!line_to(g_defense_lane,eye,g_reflex) &&
                    (!g_defense_has_side || !line_to(g_defense_side,eye,g_reflex))){
                    trace_tactic("defense_lanes_blocked",origin,g_defense_position);
                    remember_defense_failure(g_defense_position,now);
                    g_defense_valid=false;
                    g_defense_until=now;
                }
            }
        }
        if(g_defense_valid && now-g_defense_since>=0.6 && g_damage_at>g_defense_damage_at){
            if(nav_at(origin,g_defense_position,48.0)) remember_defense_failure(origin,now);
            trace_tactic("defense_took_damage",origin,g_defense_position);
            g_defense_valid=false;
            g_defense_until=now;
        }
        if(g_defense_valid && now-g_defense_since>=1.2 &&
            g_audio_kind==cue_shot && g_audio_at>g_defense_audio_at && now-g_audio_at<0.7){
            new Float:yaw=floatatan2(g_defense_lane[1]-origin[1],g_defense_lane[0]-origin[0],degrees);
            if(floatabs(angle_delta(g_audio_yaw,yaw))>80.0) g_defense_until=now;
            g_defense_audio_at=g_audio_at;
        }
    }
    if(now>=g_defense_until) plan_defense(origin,objective,now);
    new goal[8];
    copy(goal,charsmax(goal),planted ? "defend" : "cover");
    if(!g_defense_valid){
        actor_reason(goal,"no_visible_lane");
        return;
    }
    if(!nav_at(origin,g_defense_position,22.0)){
        actor_reason(goal,"move_to_defense_position");
        if(nav_motion(origin,g_defense_position,now,g_move_yaw,g_move_speed,22.0)) return;
        if(g_nav_result==nav_unavailable) g_defense_progress=floatmin(g_defense_progress,now-2.0);
        return;
    }
    new Float:eye[3];
    eye_position(g_reflex,eye);
    new bool:primary=line_to(g_defense_lane,eye,g_reflex);
    // A brief secondary check does not send movement toward that lane.
    new bool:check_side=g_defense_has_side && (!primary ||
        floatround((now-g_defense_since)*10.0,floatround_floor)%65>=52);
    if(check_side && line_to(g_defense_side,eye,g_reflex)){
        g_look_fixed=true;
        copy_point(g_look_point,g_defense_side);
        actor_reason(goal,"check_secondary_lane");
    }else if(primary){
        g_look_fixed=true;
        copy_point(g_look_point,g_defense_lane);
        actor_reason(goal,g_defense_seen_lane ? "watch_last_seen_lane" : "watch_visible_lane");
    }else actor_reason(goal,"defense_lane_obstructed");
}

bool:drop_jump_clear(const Float:from[3],const Float:goal[3],trace)
{
    new Float:rise=goal[2]-from[2],Float:xy=nav_plane_distance(from,goal);
    if(rise<12.0 || rise>51.0 || xy<8.0 || xy>88.0) return false;
    new Float:up[3],Float:across[3],Float:down[3],Float:normal[3],Float:landing[3],Float:f;
    copy_point(up,from);up[2]+=45.0;
    copy_point(across,goal);across[2]=up[2];
    if(!nav_hull(from,up,trace) || !nav_hull(up,across,trace)) return false;
    copy_point(down,across);down[2]-=52.0;
    engfunc(EngFunc_TraceHull,across,down,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecPlaneNormal,normal);get_tr2(trace,TR_vecEndPos,landing);
    new Float:climb=landing[2]-from[2];
    return f<1.0 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid) && normal[2]>=0.7 &&
        climb>18.0 && climb<=43.0 && floatabs(landing[2]-goal[2])<=8.0;
}

bool:drop_takeoff(const Float:origin[3],const Float:goal[3],Float:takeoff[3],trace)
{
    new Float:best=999999.0,Float:above[3],Float:below[3],Float:point[3],Float:normal[3],Float:f;
    for(new n=0;n<8;n++){
        copy_point(above,goal);
        above[0]+=64.0*floatcos(float(n*45),degrees);
        above[1]+=64.0*floatsin(float(n*45),degrees);
        above[2]+=12.0;copy_point(below,above);below[2]-=72.0;
        engfunc(EngFunc_TraceHull,above,below,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
        get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecPlaneNormal,normal);
        if(f>=1.0 || get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid) || normal[2]<0.7) continue;
        get_tr2(trace,TR_vecEndPos,point);point[2]+=0.5;
        new Float:d=get_distance_f(origin,point);
        if(d>=best || !drop_jump_clear(point,goal,trace) || !nav_walk(origin,point,trace)) continue;
        copy_point(takeoff,point);best=d;
    }
    return best<999999.0;
}

bool:track_drop_progress(const Float:origin[3],const Float:goal[3],Float:now,leg)
{
    new Float:distance=get_distance_f(origin,goal);
    if(!g_drop_start || g_drop_leg!=leg || distance+7.0<g_drop_best){
        g_drop_leg=leg;
        g_drop_start=now;
        g_drop_best=distance;
    }
    if(now-g_drop_start<2.8) return true;
    trace_tactic("c4_approach_stalled",origin,goal);
    g_drop_retry=now+4.0;
    g_drop_start=g_jump_until=0.0;
    g_drop_has_takeoff=false;
    nav_clear_path();
    return false;
}

bool:pursue_drop(const Float:origin[3],const Float:item[3],Float:now)
{
    if(now<g_drop_retry) return false;
    new Float:goal[3],Float:above[3];
    copy_point(above,item);
    above[2]+=66.0;
    new trace=create_tr2();
    // Obtain the standing-height target from measured support, not from
    // a fixed offset above the model origin.
    if(!stand_below(above,84.0,goal,trace) || floatabs(goal[2]-item[2]-36.0)>15.0){
        free_tr2(trace);
        g_drop_retry=now+1.5;
        return false;
    }
    new bool:grounded=bool:(pev(g_reflex,pev_flags)&FL_ONGROUND);
    if(grounded && now>=g_next_jump && goal[2]-origin[2]>12.0 && nav_plane_distance(origin,goal)<352.0){
        if(drop_jump_clear(origin,goal,trace)){
            g_jump_heading=floatatan2(goal[1]-origin[1],goal[0]-origin[0],degrees);
            g_jump_until=now+0.38;
            trace_tactic("c4_takeoff_ready",origin,goal);
        }else if(now>=g_drop_plan_at){
            g_drop_has_takeoff=drop_takeoff(origin,goal,g_drop_takeoff,trace);
            g_drop_plan_at=now+0.65;
        }
    }
    free_tr2(trace);
    if(now<g_jump_until){
        g_move_yaw=g_jump_heading;
        g_move_speed=190.0;
        actor_reason("objective","reachable_c4_ledge");
        return true;
    }
    if(g_drop_has_takeoff && !nav_at(origin,g_drop_takeoff,10.0)){
        if(!track_drop_progress(origin,g_drop_takeoff,now,1)) return false;
        actor_reason("objective","approach_c4_takeoff");
        if(nav_motion(origin,g_drop_takeoff,now,g_move_yaw,g_move_speed,10.0)) return true;
    }
    if(!track_drop_progress(origin,goal,now,2)) return false;
    actor_reason("objective",now==g_drop_seen_at ? "seen_dropped_c4" : "last_seen_c4");
    if(!nav_motion(origin,goal,now,g_move_yaw,g_move_speed,7.0) && g_nav_result==nav_unavailable){
        g_drop_retry=now+2.0;
        g_drop_start=g_jump_until=0.0;
        g_drop_has_takeoff=false;
        return false;
    }
    return true;
}

bool:tactical_trace_allowed()
{
    if(!g_retake_trace || !get_pcvar_num(g_retake_trace) || !owned_reflex()) return false;
    new ip[32];
    get_cvar_string("ip",ip,charsmax(ip));
    return equal(ip,"127.0.0.1")!=0;
}

trace_tactic(const event[],const Float:origin[3],const Float:goal[3])
{
    if(!tactical_trace_allowed()) return;
    server_print("[RC_TACTIC] userid=%d life=%d round=%d time=%.3f event=%s from=%.1f,%.1f,%.1f to=%.1f,%.1f,%.1f",
        g_reflex_userid,g_player_life[g_reflex],g_round,get_gametime(),event,
        origin[0],origin[1],origin[2],goal[0],goal[1],goal[2]);
}

trace_retake(const event[],const Float:origin[3],Float:cost0=-1.0,Float:cost1=-1.0,entry=NAV_NONE,next=NAV_NONE)
{
    if(!g_plant_observed || !tactical_trace_allowed() || cs_get_user_team(g_reflex)!=CS_TEAM_CT) return;
    server_print("[RC_RETAKE_PLAN] userid=%d life=%d round=%d time=%.3f event=%s reason=%s site=%d known=%d cost0=%.1f cost1=%.1f from=%.1f,%.1f,%.1f entry=%d next=%d",
        g_reflex_userid,g_player_life[g_reflex],g_round,get_gametime(),event,g_reason,g_site_choice,g_bomb_ent!=0,
        cost0,cost1,origin[0],origin[1],origin[2],entry,next);
}

site_by_cost(Float:first,Float:second,round,bool:retake)
{
    if(first==second || (!retake && floatmax(first,second)<=1.25*floatmin(first,second))) return round%2;
    return second<first ? 1 : 0;
}

bool:site_target(CsTeams:team,const Float:origin[3],Float:goal[3])
{
    new a=nav_team_site(team,0),b=nav_team_site(team,1);
    if(a<0 && b<0) return false;
    if(g_site_choice<0){
        new Float:da=-1.0,Float:db=-1.0;
        if(a<0) g_site_choice=1;
        else if(b<0) g_site_choice=0;
        else{
            // Compare actual directed routes from the current floor. Two goals
            // separated by a wall or a drop can look equally close in 3D.
            static Float:costA[NAV_LIMIT],Float:costB[NAV_LIMIT],parentsA[NAV_LIMIT],parentsB[NAV_LIMIT];
            new trace=create_tr2();
            da=nav_at(origin,g_nav_node[a],22.0) ? 0.0 : 999999.0;
            db=nav_at(origin,g_nav_node[b],22.0) ? 0.0 : 999999.0;
            new Float:now=get_gametime();
            nav_goal_costs(g_nav_node[a],trace,costA,parentsA,g_reflex,NAV_NONE,NAV_NONE,now);
            nav_goal_costs(g_nav_node[b],trace,costB,parentsB,g_reflex,NAV_NONE,NAV_NONE,now);
            for(new n=0;n<g_nav_count;n++){
                new Float:attach=get_distance_f(origin,g_nav_node[n]);
                if(nav_recent_failure(NAV_NONE,n,now) || (attach+costA[n]>=da && attach+costB[n]>=db)) continue;
                if(nav_plane_distance(origin,g_nav_node[n])<2.0){
                    // Price the same occupied outgoing edges that nav_plan
                    // can execute, independently for each site.
                    if(attach>=2.0) continue;
                    if(parentsA[n]!=NAV_NONE) da=floatmin(da,attach+costA[n]);
                    if(parentsB[n]!=NAV_NONE) db=floatmin(db,attach+costB[n]);
                    continue;
                }
                if(!nav_walk(origin,g_nav_node[n],trace)) continue;
                da=floatmin(da,attach+costA[n]);db=floatmin(db,attach+costB[n]);
            }
            free_tr2(trace);
            g_site_choice=site_by_cost(da,db,g_round,g_plant_observed && team==CS_TEAM_CT);
        }
        trace_retake("site_choice",origin,da,db);
    }
    new node=nav_team_site(team,g_site_choice);
    if(node==NAV_NONE) return false;
    copy_point(goal,g_nav_node[node]);
    return true;
}

// Waypoint replans may keep returning a motor command at a solid corner.
// Measure the actor across replans, only while the same site owns movement.
bool:site_motion_stalled(const Float:origin[3],Float:now)
{
    if(g_site_watch_id!=g_site_choice || now-g_site_watch_sample>0.35 ||
        nav_plane_distance(g_site_watch_origin,origin)>=24.0){
        g_site_watch_id=g_site_choice;
        g_site_watch_at=now;
        copy_point(g_site_watch_origin,origin);
    }
    g_site_watch_sample=now;
    return now-g_site_watch_at>=4.0;
}

tactical_goal(CsTeams:team,const Float:origin[3],const Float:eye[3],Float:now)
{
    g_move_speed=0.0;g_look_fixed=g_follow_view=false;
    new Float:goal[3],clip,reserve;
    g_holding_defuse=g_plant_observed && team==CS_TEAM_CT && !g_hold &&
        get_ent_data(g_reflex,"CBasePlayer","m_bIsDefusing")!=0;
    if(g_holding_defuse && known_bomb(eye,goal)){
        actor_reason("defuse","holding_use");
        copy_point(g_look_point,goal);g_look_fixed=true;
        return;
    }
    get_user_weapon(g_reflex,clip,reserve);
    if(g_contact && clip==0 && reserve>0 && !g_hold && nearby_cover(origin,g_last_detection,goal)){
        actor_reason("reload","reachable_cover");
        nav_motion(origin,goal,now,g_move_yaw,g_move_speed);
        return;
    }
    if(g_contact){actor_reason("engage","visible_enemy");return;}
    if(now<g_scan_until && !(g_plant_observed && team==CS_TEAM_T)){
        actor_reason("investigate","recent_damage");
        return;
    }
    if(g_hold){actor_reason("hold","operator_order");return;}
    if(g_plant_observed && team==CS_TEAM_CT && known_bomb(eye,goal)){
        if(g_defuser>0 && g_defuser!=g_reflex && is_user_alive(g_defuser) && g_player_life[g_defuser]==g_defuser_life
            && get_ent_data(g_defuser,"CBasePlayer","m_bIsDefusing")){
            defend_site(origin,goal,now);
            return;
        }
        new Float:remaining=g_bomb_deadline-now,Float:required=cs_get_user_defuse(g_reflex) ? 5.2 : 10.2;
        if(remaining<required){retreat_from_bomb(origin,goal,now);return;}
        new trace=create_tr2(), bool:canUse=nav_plane_distance(eye,goal)>=8.0 &&
            get_distance_f(eye,goal)<=62.0 && (pev(g_reflex,pev_flags)&FL_ONGROUND) &&
            visible_drop_point(g_bomb_ent,eye,goal,trace);
        free_tr2(trace);
        if(canUse){
            actor_reason("defuse","ready_to_use");g_look_fixed=true;copy_point(g_look_point,goal);
        }else{
            new Float:approach[3];
            if(!defuse_position(origin,goal,now,approach)){actor_reason("defuse","no_use_position");return;}
            actor_reason("defuse","approach_use_position");
            if(nav_motion(origin,approach,now,g_move_yaw,g_move_speed,4.0)){
                if(remaining<required+defuse_travel(origin,approach)/205.0) retreat_from_bomb(origin,goal,now);
            }else{
                actor_reason("defuse","route_to_bomb_blocked");
                if(g_nav_result==nav_unavailable) g_use_goal_until=-(now+0.9);
            }
        }
        return;
    }
    if(g_plant_observed && team==CS_TEAM_T && (known_bomb(eye,goal) || g_own_plant)){
        if(!g_bomb_ent) copy_point(goal,g_plant_origin);
        defend_site(origin,goal,now);
        return;
    }
    if(team==CS_TEAM_T && !g_manual_follow && !g_plant_observed && !user_has_weapon(g_reflex,CSW_C4)){
        if(known_drop(eye,goal)){
            remember_cue(cue_drop,bearing(eye,goal),now);
            if(!g_drop_seen_at || get_distance_f(goal,g_drop_seen)>12.0){
                g_drop_start=g_jump_until=g_drop_retry=g_drop_plan_at=0.0;g_drop_has_takeoff=false;
            }
            g_drop_seen_at=now;copy_point(g_drop_seen,goal);
        }
        if(g_drop_seen_at>0.0 && now-g_drop_seen_at<=4.0 && pursue_drop(origin,g_drop_seen,now)) return;
    }else{
        g_drop_start=g_jump_until=0.0;
    }
    if(!g_manual_follow && !g_plant_observed && known_carrier(team,eye,goal)){
        new Float:spacing=get_distance_f(origin,goal);
        if(spacing>155.0) g_following=true;
        else if(spacing<100.0) g_following=false;
        actor_reason("objective","escort_visible_carrier");
        if(g_following && !nav_motion(origin,goal,now,g_move_yaw,g_move_speed,95.0)) actor_reason("regroup","unreachable_carrier");
        return;
    }
    if(team==CS_TEAM_T && !g_manual_follow && !g_plant_observed && user_has_weapon(g_reflex,CSW_C4)
        && (cs_get_user_mapzones(g_reflex)&CS_MAPZONE_BOMBTARGET)){
        actor_reason("plant","inside_plant_zone");return;
    }
    if(!g_roam && leader_point(team,now,goal) && (!g_site_in_progress || g_manual_follow)){
        new Float:distance=get_distance_f(origin,goal);
        if(distance<100.0) g_following=false;
        if(distance>155.0) g_following=true;
        if(g_following){
            if(nav_motion(origin,goal,now,g_move_yaw,g_move_speed,95.0)){
                actor_reason("follow","reachable_anchor");
                g_follow_view=g_move_speed>0.0;
                if(g_follow_view) select_follow_view(eye,now);
                return;
            }
            if(rejoin_trail(origin)){
                actor_reason("regroup","reachable_leader_trail");
                g_follow_view=true;
                select_follow_view(eye,now);
                return;
            }
            if(g_manual_follow){actor_reason("regroup","unreachable_anchor");return;}
        }else if(g_manual_follow || now-g_leader_idle<2.5){
            actor_reason("follow","spacing");return;
        }
    }
    else if(g_manual_follow){
        if(g_trail_count && now-g_anchor_at<=12.0 && rejoin_trail(origin)){
            actor_reason("regroup","last_observed_trail");
            g_follow_view=true;
            select_follow_view(eye,now);
        }
        else actor_reason("regroup","waiting_for_leader_signal");
        return;
    }
    actor_reason("objective",g_plant_observed ? "searching_sites" : "approach_site");
    if(g_site_search_exhausted){
        // A new local cue can justify another route search. It does not
        // identify the bombsite. Time alone cannot erase two failed sites.
        if(g_audio_at>g_site_failed_sound && g_audio_kind==cue_shot && now-g_audio_at<1.0 ||
            g_detection_at>g_site_failed_detection && now-g_detection_at<1.2){
            g_site_search_exhausted=false;
            g_site_failed[0]=g_site_failed[1]=0;
            g_site_choice=-1;
        }else{
            if(site_target(team,origin,goal)) defend_site(origin,goal,now);
            if(!g_look_fixed && g_move_speed==0.0) actor_reason("objective","site_search_exhausted");
            return;
        }
    }
    if(!site_target(team,origin,goal)){actor_reason("objective","map_route_unavailable");return;}
    if(now<g_site_retry){actor_reason("objective","route_recovery");return;}
    g_site_in_progress=true;
    if(nav_at(origin,goal,22.0)){
        if(g_plant_observed && team==CS_TEAM_CT){
            if(g_site_sweep!=g_site_choice){
                g_site_sweep=g_site_choice;g_site_sweep_at=now;g_site_sweep_yaw=g_yaw;
            }
            if(now-g_site_sweep_at<2.1){
                new step=min(2,floatround((now-g_site_sweep_at)/0.7,floatround_floor));
                new Float:yaw=g_site_sweep_yaw+float(step*120);
                copy_point(g_look_point,eye);
                g_look_point[0]+=128.0*floatcos(yaw,degrees);
                g_look_point[1]+=128.0*floatsin(yaw,degrees);
                g_look_fixed=true;
                actor_reason("objective","scan_plant_site");
                return;
            }
        }
        if(g_plant_observed || team==CS_TEAM_T){
            new alternate=1-g_site_choice;
            if(nav_team_site(team,alternate)>=0 && !g_site_failed[alternate]){
                g_site_failed[g_site_choice]=1;
                g_site_choice=alternate;
                trace_retake("site_searched",origin);
                g_site_retry=now+0.75;
                g_site_route_failures=0;
                nav_clear_path();
                return;
            }
        }
        defend_site(origin,goal,now);
        return;
    }
    // Sample ownership even between path search attempts. The retry cooldown
    // must not continually reset stationary time at the same obstruction.
    new bool:stalled=site_motion_stalled(origin,now);
    if(nav_motion(origin,goal,now,g_move_yaw,g_move_speed)){
        if(!stalled){
            g_site_route_failures=0;
            return;
        }
        actor_reason("objective","site_motion_stalled");
        g_move_speed=0.0;
    }else{
        actor_reason("objective",g_nav_result==nav_unavailable ? "unreachable_site" : "route_recovery");
        if(!stalled && (g_nav_result!=nav_unavailable || ++g_site_route_failures<3)) return;
    }
    g_site_failed[g_site_choice]=1;
    new alternate=1-g_site_choice;
    if(nav_team_site(team,alternate)>=0 && !g_site_failed[alternate]) g_site_choice=alternate;
    else if(g_plant_observed && team==CS_TEAM_CT){
        g_site_search_exhausted=true;
        g_site_failed_sound=g_audio_at;
        g_site_failed_detection=g_detection_at;
    }else{
        g_site_failed[0]=g_site_failed[1]=0;
        g_site_choice=-1;
    }
    trace_retake("site_route_failed",origin);
    g_site_retry=now+1.25;
    g_site_route_failures=0;
    g_site_watch_id=-1;
    nav_clear_path();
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
    set_cue_scope(g_round,g_reflex_userid,_:team);
    new Float:now=get_gametime(),Float:dt=now-g_motor_at;
    if(g_motor_at==0.0 || dt<0.0){g_motor_at=now;return;}
    if(dt<0.010) return;
    g_motor_at=now;
    new Float:tick_interval=dt;
    dt=floatmin(dt,0.05);
    buy_actor(team,now);
    if(g_frozen || !lobby_is_local()) return;
    new Float:origin[3],Float:eye[3],Float:target[3],Float:punch[3],Float:velocity[3],Float:angles[3];
    pev(g_reflex,pev_origin,origin);eye_position(g_reflex,eye);
    sample_actor_motion(origin,tick_interval,now);
    if(now>=g_perception_at){
        select_contact(team,eye);
        g_perception_at=now+0.045;
    }
    if(now>=g_tactical_at){
        g_nav_jump_requested=false;
        update_approach(origin,now);
        tactical_goal(team,origin,eye,now);
        g_tactical_at=now+0.13;
        if(!g_travel_reported && get_distance_f(origin,g_spawn_origin)>160.0){
            g_travel_reported=true;server_print("Lobby Reflex patrol displacement exceeded 160 units");
        }
    }
    new buttons,clip,reserve,Float:desired_yaw=g_yaw,Float:desired_pitch=0.0;
    new weapon=get_user_weapon(g_reflex,clip,reserve);
    new active_item=get_ent_data_entity(g_reflex,"CBasePlayer","m_pActiveItem");
    if(pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon) clip=cs_get_weapon_ammo(active_item);
    else active_item=0;
    if(weapon!=g_last_weapon){g_last_weapon=weapon;g_burst=0;g_shot_at=now+0.16;}
    new bool:combat=false, bool:aim_eligible=false;
    new trace=create_tr2();
    if(!g_holding_defuse && known_enemy(g_contact,team) && get_user_userid(g_contact)==g_contact_userid
        && g_player_life[g_contact]==g_contact_life && now-g_detection_at<0.26){
        combat=visible_body(g_contact,eye,target,trace);
        aim_eligible=combat;
        if(combat && g_precision){
            new Float:head[3];
            aim_eligible=visible_head(g_contact,eye,head,trace);
            if(aim_eligible) copy_point(target,head);
        }
    }
    if(combat && g_precision && !aim_eligible){
        if(g_precision_lost_at==0.0) g_precision_lost_at=now;
    }else g_precision_lost_at=0.0;
    if(g_probe && g_contact){
        if(combat) g_probe_contact_ticks++;
        else g_probe_lost_contact++;
    }
    new bool:watch_point=g_look_fixed;
    if(combat) copy(g_camera_intent,charsmax(g_camera_intent),"contact");
    else if(!equal(g_goal,"defuse") && !equal(g_goal,"plant") && g_audio_at>0.0 && now-g_audio_at<=0.9){
        watch_point=false;
        desired_yaw=g_audio_yaw;
        if(g_audio_lag<0) g_audio_lag=floatround((now-g_audio_at)*1000.0);
        copy(g_camera_intent,charsmax(g_camera_intent),g_audio_kind==cue_shot ? "heard_shot" : "heard_step");
    }
    else if(now<g_scan_until && !equal(g_goal,"defuse") && !equal(g_goal,"plant")){
        watch_point=false;
        desired_yaw=g_scan_yaw;
        copy(g_camera_intent,charsmax(g_camera_intent),"investigate");
    }else if(watch_point) copy(g_camera_intent,charsmax(g_camera_intent),"objective");
    else if(g_detection_at>0.0 && now-g_detection_at<1.2){
        desired_yaw=floatatan2(g_last_detection[1]-eye[1],g_last_detection[0]-eye[0],degrees);
        copy(g_camera_intent,charsmax(g_camera_intent),"last_seen");
    }else if(g_move_speed>0.0){
        desired_yaw=g_follow_view ? g_follow_yaw : g_move_yaw;
        copy(g_camera_intent,charsmax(g_camera_intent),g_follow_view ? "corridor" : "movement");
    }else if(idle_cue_yaw(eye,now,desired_yaw)){
        copy(g_camera_intent,charsmax(g_camera_intent),"memory_cue");
    }else copy(g_camera_intent,charsmax(g_camera_intent),"idle");
    if(!combat && watch_point) copy_point(target,g_look_point);
    if(combat || watch_point){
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
    new bool:fast_turn=combat && practice_quick_turn(g_contact);
    new Float:yaw_limit=fast_turn ? 1440.0 : (combat && !g_precision ? 595.0 : 360.0);
    g_yaw=turn_axis(g_yaw,desired_yaw,g_yaw_velocity,dt,yaw_limit,fast_turn ? 7000.0 : 1100.0,fast_turn ? 22.0 : 10.0);
    g_yaw=angle_delta(g_yaw,0.0);
    g_pitch=floatclamp(turn_axis(g_pitch,desired_pitch,g_pitch_velocity,dt,fast_turn ? 720.0 : 250.0,
        fast_turn ? 7000.0 : 1100.0,fast_turn ? 22.0 : 10.0),-72.0,72.0);
    angles[0]=g_pitch;angles[1]=g_yaw;
    if(equal(g_goal,"plant") && !combat){
        if(weapon==CSW_C4) buttons|=IN_ATTACK;
        else engclient_cmd(g_reflex,"weapon_c4");
    }else if(equal(g_goal,"defuse") && g_look_fixed && !combat &&
        (g_holding_defuse || (floatabs(angle_delta(g_yaw,desired_yaw))<18.0 &&
        floatabs(angle_delta(g_pitch,desired_pitch))<18.0))){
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
            if(practice_fire_allowed(g_contact,now) && visible_hit(g_contact,eye,line,trace,g_precision)) buttons|=IN_ATTACK;
        }
        if(g_probe && !(buttons&IN_ATTACK)) g_probe_aim_refused++;
    }
    new Float:speed=g_move_speed, Float:motor_heading=g_move_yaw;
    if(g_nav_jump_requested && speed>0.0 && !combat && !g_hold && now>=g_next_jump &&
        (pev(g_reflex,pev_flags)&FL_ONGROUND)){
        buttons|=IN_JUMP;
        g_next_jump=now+0.65;
        g_nav_jump_air_until=now+0.65;
        trace_tactic("rail_takeoff",origin,g_nav_node[g_short_rail]);
    }
    if(!combat && !g_hold && equal(g_reason,"reachable_c4_ledge") && now<g_jump_until){
        motor_heading=g_jump_heading;speed=200.0;
        if(now>=g_next_jump && (pev(g_reflex,pev_flags)&FL_ONGROUND)){
            buttons|=IN_JUMP;g_next_jump=now+0.85;
        }
    }
    if(combat && !equal(g_goal,"reload")){
        speed=0.0;
        pev(g_reflex,pev_velocity,velocity);
        new Float:ground_speed=floatsqroot(velocity[0]*velocity[0]+velocity[1]*velocity[1]);
        if(ground_speed>65.0 && (pev(g_reflex,pev_flags)&FL_ONGROUND)){
            motor_heading=floatatan2(-velocity[1],-velocity[0],degrees);
            speed=floatmin(ground_speed*0.8,175.0);
        }
    }
    if(g_precision_lost_at>0.0 && now-g_precision_lost_at>=0.45 && !g_hold){
        new Float:lateral[3], Float:heading=desired_yaw+(floatround((now-g_precision_lost_at)/0.8,floatround_floor)%2 ? 90.0 : -90.0);
        copy_point(lateral,origin);
        lateral[0]+=54.0*floatcos(heading,degrees);
        lateral[1]+=54.0*floatsin(heading,degrees);
        if(nav_walk(origin,lateral,trace)){motor_heading=heading;speed=130.0;}
    }
    free_tr2(trace);
    new Float:delta=angle_delta(motor_heading,g_yaw);
    if(practice_hop(now,speed,combat)) buttons|=IN_JUMP;
    // Both paths use the owned fake client. Release GoldSrc's spawn-angle
    // correction before submitting the first view managed by this controller.
    if(g_round_ready>0.0 && speed>0.0 && g_first_move==0.0) g_first_move=now;
    if(pev(g_reflex,pev_fixangle)==1) set_pev(g_reflex,pev_fixangle,0);
    engfunc(EngFunc_RunPlayerMove,g_reflex,angles,floatcos(delta,degrees)*speed,
        -floatsin(delta,degrees)*speed,0.0,buttons,0,clamp(floatround(dt*1000.0),1,50));
    if((buttons&IN_ATTACK) && active_item && weapon!=CSW_C4){
        if(g_probe) g_probe_fire_requests++;
        new after=pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon ? cs_get_weapon_ammo(active_item) : -1;
        if(consume_practice_trigger(now,clip,after)) report_practice_trigger();
        if(after>=0 && clip>after){
            g_clip_decrements+=clip-after;
            if(g_contact_at>0.0 && g_first_discharge==0.0) g_first_discharge=now;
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
    new Float:now=get_gametime();
    g_damage_at=now;
    remember_cue(cue_damage,-1,now);
    g_perception_at=g_tactical_at=0.0;
    if(!g_contact && now>=g_scan_ready){
        // A hit outside current contact requests one bounded check. Only
        // locally heard directions may replace the default blind-side turn.
        g_scan_yaw=g_audio_at>0.0 && g_audio_kind==cue_shot && now-g_audio_at<=0.7 ?
            g_audio_yaw : g_yaw+150.0;
        g_scan_until=now+0.65;
        g_scan_ready=now+1.55;
    }
    // Normal acquisition still requires current FOV and a confirming visual ray.

}

public episode_damage_pre(victim,inflictor,attacker,Float:damage,damageType)
{
    if(!g_lr_in_flight || attacker!=g_reflex || !owned_reflex()) return;
    g_episode_pending[0]=0;
    if(damage<=0.0 || !known_enemy(victim,cs_get_user_team(g_reflex))) return;
    g_episode_pending[0]=g_lr_seq;
    g_episode_pending[1]=victim;
    g_episode_pending[2]=get_user_userid(victim);
    g_episode_pending[3]=get_user_health(victim);
    g_episode_pending[4]=g_player_life[victim];
}

public episode_damage_post(victim,inflictor,attacker,Float:damage,damageType)
{
    if(!g_lr_in_flight || g_episode_pending[0]!=g_lr_seq || victim!=g_episode_pending[1] ||
        attacker!=g_reflex || !owned_reflex() || !is_user_connected(victim)) return;
    g_episode_pending[0]=0;
    if(g_episode_pending[2]!=get_user_userid(victim) || g_episode_pending[4]!=g_player_life[victim]) return;
    new loss=clamp(g_episode_pending[3]-max(0,get_user_health(victim)),0,100);
    g_episode_out=min(3200,g_episode_out+loss);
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
    g_bomb_deadline=g_planted_at+get_cvar_float("mp_c4timer");
    g_bomb_ent=g_defuser=0;g_site_choice=g_site_watch_id=g_site_sweep=-1;
    g_site_failed[0]=g_site_failed[1]=g_site_route_failures=0;
    g_escape_until=g_use_goal_until=g_site_retry=0.0;
    reset_defense();
    g_own_plant=false;
    g_site_in_progress=g_site_search_exhausted=false;
    g_holding_defuse=false;
    g_tactical_at=0.0;
    nav_reset();
    copy(g_bomb,charsmax(g_bomb),"planted");
    if(owned_reflex() && is_user_alive(g_reflex)) remember_cue(cue_plant,-1,get_gametime());
    if(planter==g_reflex && owned_reflex()){
        copy(g_last,charsmax(g_last),"plant_confirmed");
        g_own_plant=true;
        pev(g_reflex,pev_origin,g_plant_origin);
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
    g_plant_observed=g_holding_defuse=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"defused");
    if(defuser==g_reflex && owned_reflex()) copy(g_last,charsmax(g_last),"defuse_confirmed");
}
public bomb_explode(planter,defuser)
{
    g_plant_observed=g_holding_defuse=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"exploded");
}
public actor_bomb_drop(){g_drop_seen_at=0.0;if(!g_plant_observed) copy(g_bomb,charsmax(g_bomb),"dropped");}
public actor_bomb_pickup(){
    g_drop_seen_at=0.0;
    if(g_plant_observed) return;
    copy(g_bomb,charsmax(g_bomb),"carried");
    if(!owned_reflex()) return;
    new record[96],name[32],userid;
    read_logargv(0,record,charsmax(record));
    parse_loguser(record,name,charsmax(name),userid);
    if(userid!=g_reflex_userid) return;
    copy(g_last,charsmax(g_last),"drop_pickup_confirmed");
    new Float:origin[3];
    pev(g_reflex,pev_origin,origin);
    trace_tactic("c4_engine_pickup",origin,origin);
}
public actor_new_round()
{
    cancel_approach(lr_life_ended);
    g_round++;
    g_round_ready=0.0;g_frozen=true;g_plant_observed=false;g_bomb_ent=g_defuser=0;
    copy(g_bomb,charsmax(g_bomb),"unknown");
    reset_actor_life();
}
public actor_live_round(){g_round_ready=get_gametime();g_tactical_at=g_perception_at=0.0;g_frozen=false;}
public actor_death(id)
{
    pilot_death(id);
    if(id==g_reflex && owned_reflex()){
        if(g_probe) server_print("Lobby life ended: visible=%d rounds_executed=%d",g_visible_samples,g_clip_decrements);
        reset_actor_life();
        actor_reason("hold","actor_dead");
    }
}
