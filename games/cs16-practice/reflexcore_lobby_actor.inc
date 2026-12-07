#include <fakemeta>
#include <csx>

#define LOBBY_VERSION "1.8"

new g_reflex, g_reflex_userid, g_leader_userid[PLAYER_LIMIT+1];
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
new g_reflex_serial;
#endif
new g_player_life[PLAYER_LIMIT+1], g_round, bool:g_frozen=true;
new bool:g_hold[PLAYER_LIMIT+1], bool:g_roam[PLAYER_LIMIT+1], bool:g_precision[PLAYER_LIMIT+1], bool:g_manual_follow[PLAYER_LIMIT+1];
new Float:g_damage_at[PLAYER_LIMIT+1], Float:g_scan_until[PLAYER_LIMIT+1], Float:g_scan_yaw[PLAYER_LIMIT+1];
new Float:g_leader_idle[PLAYER_LIMIT+1], Float:g_leader_sample[PLAYER_LIMIT+1][3], Float:g_trail[PLAYER_LIMIT+1][16][3];
new g_trail_next[PLAYER_LIMIT+1], g_trail_count[PLAYER_LIMIT+1], g_trail_userid[PLAYER_LIMIT+1], g_trail_life[PLAYER_LIMIT+1];
new Float:g_round_ready, Float:g_first_move[PLAYER_LIMIT+1], Float:g_first_discharge[PLAYER_LIMIT+1];
new Float:g_precision_lost_at[PLAYER_LIMIT+1];
new g_camera_intent[PLAYER_LIMIT+1][12];
new Float:g_shot_at[PLAYER_LIMIT+1], Float:g_reload_at[PLAYER_LIMIT+1];
new Float:g_yaw[PLAYER_LIMIT+1], Float:g_pitch[PLAYER_LIMIT+1], Float:g_yaw_velocity[PLAYER_LIMIT+1], Float:g_pitch_velocity[PLAYER_LIMIT+1];
new Float:g_move_yaw[PLAYER_LIMIT+1], Float:g_move_speed[PLAYER_LIMIT+1], Float:g_spawn_origin[PLAYER_LIMIT+1][3];
new g_last_weapon[PLAYER_LIMIT+1], g_buy_attempts[PLAYER_LIMIT+1], g_burst[PLAYER_LIMIT+1], g_visible_samples[PLAYER_LIMIT+1], g_clip_decrements[PLAYER_LIMIT+1];
new g_probe_contact_ticks[PLAYER_LIMIT+1], g_probe_ready_ticks[PLAYER_LIMIT+1], g_probe_fire_requests[PLAYER_LIMIT+1];
new g_probe_lost_contact[PLAYER_LIMIT+1], g_probe_aim_refused[PLAYER_LIMIT+1], g_probe_hits[PLAYER_LIMIT+1];
new g_cell_transitions[PLAYER_LIMIT+1], bool:g_travel_reported[PLAYER_LIMIT+1], Float:g_next_buy[PLAYER_LIMIT+1];
new bool:g_following[PLAYER_LIMIT+1], bool:g_anchor_valid[PLAYER_LIMIT+1], Float:g_anchor[PLAYER_LIMIT+1][3], Float:g_anchor_at[PLAYER_LIMIT+1];
new g_goal[PLAYER_LIMIT+1][20],g_reason[PLAYER_LIMIT+1][36],g_last[PLAYER_LIMIT+1][32];
new bool:g_probe;
new bool:g_look_fixed[PLAYER_LIMIT+1], Float:g_look_point[PLAYER_LIMIT+1][3];
new g_bomb[14]="unknown", bool:g_plant_observed, Float:g_planted_at;
new g_bomb_ent[PLAYER_LIMIT+1], g_defuser, g_defuser_life, g_defuser_userid, g_defuser_serial;
new Float:g_defense_position[PLAYER_LIMIT+1][3], Float:g_defense_lane[PLAYER_LIMIT+1][3], Float:g_defense_until[PLAYER_LIMIT+1];
new bool:g_defense_seen_lane[PLAYER_LIMIT+1];
new Float:g_next_jump[PLAYER_LIMIT+1], Float:g_jump_until[PLAYER_LIMIT+1], Float:g_jump_heading[PLAYER_LIMIT+1], Float:g_drop_retry[PLAYER_LIMIT+1];
new Float:g_drop_start[PLAYER_LIMIT+1], Float:g_drop_best[PLAYER_LIMIT+1];

#include "reflexcore_lobby_learning.inc"

new Float:g_episode_start, Float:g_episode_distance, Float:g_episode_goal[3], Float:g_episode_last_at;
new Float:g_episode_origin[3], Float:g_episode_stationary, Float:g_episode_retry;
new g_episode_hp, g_episode_last_hp, g_episode_stall, g_episode_out, g_episode_pending[5];
new bool:g_episode_contact;
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
new g_last_move_witness;
#endif

#include "reflexcore_lobby_navigation.inc"
#include "reflexcore_lobby_senses.inc"

bool:approach_life_matches()
{
    return g_reflex>0 && g_reflex_userid==g_lr_actor
        && g_player_life[g_reflex]==g_lr_life && g_round==g_lr_round;
}

finish_approach(reason, const Float:origin[3], Float:now)
{
    if(!g_lr_in_flight) return;
    if(learning_mode()==LEARN_OFF) reason=lr_mode_disabled;
    new elapsed=clamp(floatround((now-g_episode_start)*1000.0),1,LEARN_HORIZON);
    new bool:current_life=approach_life_matches() && owned_reflex();
    new Float:distance=current_life ? get_distance_f(origin,g_episode_goal) :
        get_distance_f(g_episode_origin,g_episode_goal);
    new progress=clamp(floatround((g_episode_distance-distance)/g_episode_distance*10000.0),0,10000);
    if(current_life) g_episode_last_hp=max(0,get_user_health(g_reflex));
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

update_approach(const Float:origin[3],Float:now,contact)
{
    if(!g_lr_in_flight) return;
    if(!approach_life_matches()){
        finish_approach(lr_life_ended,g_episode_origin,now);
        return;
    }
    if(contact) g_episode_contact=true;
    g_episode_last_hp=max(0,get_user_health(g_reflex));
    if(g_frozen || (!equal(g_goal[g_reflex],"objective") && !g_episode_contact && !equal(g_goal[g_reflex],"plant"))){
        finish_approach(lr_goal_changed,origin,now);
        return;
    }
    new Float:dt=floatmin(now-g_episode_last_at,0.25);
    if(g_episode_contact || g_hold[g_reflex] || get_distance_f(origin,g_episode_origin)>=8.0){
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
    if(approach_life_matches() && owned_reflex()) pev(g_reflex,pev_origin,origin);
    finish_approach(reason,origin,get_gametime());
}

actor_userid(actor)
{
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    return owner_bots_actor_userid(actor);
#else
    return actor==g_reflex ? g_reflex_userid : 0;
#endif
}

bool:owned_actor(actor)
{
    if(actor<1 || actor>get_maxplayers()) return false;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    return !g_owner_removing[actor] && owner_bots_current(actor);
#else
    return actor==g_reflex && is_user_connected(actor) && is_user_bot(actor)
        && get_user_userid(actor)==g_reflex_userid && pev_valid(actor) && pev_serial(actor)==g_reflex_serial;
#endif
}

stock bool:owned_reflex()
{
    return owned_actor(g_reflex);
}

reset_reflex_route(actor)
{
    nav_reset(actor,actor_userid(actor),g_player_life[actor]);
}

refresh_reflex_perception_and_tactics(actor)
{
    if(owned_actor(actor)) refresh_actor_perception_and_tactics(actor,actor_userid(actor),g_player_life[actor]);
}

bool:move_reflex_toward(actor,const Float:origin[3],const Float:goal[3],Float:now,Float:radius=16.0)
{
    new life=g_player_life[actor], zone_goal;
    if(route_matches(actor,actor_userid(actor),life) && equal(g_goal[actor],"objective") && equal(g_reason[actor],"approach_site"))
        zone_goal=1+g_actor_route[actor][route_objective_site];
    return nav_motion(actor,actor_userid(actor),life,origin,goal,now,
        g_move_yaw[actor],g_move_speed[actor],radius,zone_goal);
}

actor_reason(actor,const goal[],const reason[])
{
    copy(g_goal[actor],charsmax(g_goal[]),goal);
    copy(g_reason[actor],charsmax(g_reason[]),reason);
}

reset_actor_life(actor)
{
    reset_actor_senses(actor);
    g_defense_until[actor]=g_next_jump[actor]=g_jump_until[actor]=g_drop_retry[actor]=g_drop_start[actor]=0.0;
    if(actor==g_reflex) cancel_approach(lr_life_ended);
    if(actor==g_reflex) g_episode_retry=0.0;
    if(owned_actor(actor)) bind_actor_route(actor,actor_userid(actor),g_player_life[actor]);
    g_shot_at[actor]=g_reload_at[actor]=g_next_buy[actor]=0.0;
    g_damage_at[actor]=g_scan_until[actor]=0.0;
    g_first_move[actor]=g_first_discharge[actor]=g_precision_lost_at[actor]=0.0;
    g_leader_idle[actor]=0.0;
    g_trail_next[actor]=g_trail_count[actor]=g_trail_userid[actor]=g_trail_life[actor]=0;
    copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"idle");
    g_yaw_velocity[actor]=g_pitch_velocity[actor]=g_move_speed[actor]=g_anchor_at[actor]=0.0;
    g_last_weapon[actor]=0;
    g_buy_attempts[actor]=g_burst[actor]=g_visible_samples[actor]=g_clip_decrements[actor]=g_cell_transitions[actor]=0;
    g_probe_contact_ticks[actor]=g_probe_ready_ticks[actor]=g_probe_fire_requests[actor]=0;
    g_probe_lost_contact[actor]=g_probe_aim_refused[actor]=g_probe_hits[actor]=0;
    g_following[actor]=g_anchor_valid[actor]=g_travel_reported[actor]=g_look_fixed[actor]=false;
    copy(g_last[actor],charsmax(g_last[]),"none");
    new Float:angle[3];
    if(owned_actor(actor)){
        pev(actor,pev_origin,g_spawn_origin[actor]);
        pev(actor,pev_v_angle,angle);
    }
    g_yaw[actor]=g_move_yaw[actor]=angle[1];
    g_pitch[actor]=angle[0];
    actor_reason(actor,"follow","waiting_for_life");
}

remove_reflex()
{
    if(owned_reflex()){
        retire_actor_route(g_reflex,g_reflex_userid,g_player_life[g_reflex]);
        server_cmd("kick #%d",g_reflex_userid);
        server_exec();
    }
    g_precision[0]=g_precision[g_reflex];
    g_leader_userid[g_reflex]=0;
    g_reflex=g_reflex_userid=0;
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
    g_reflex_serial=0;
#endif
    reset_actor_life(0);
}

#include "reflexcore_lobby_fakeclient.inc"

join_reflex(team,leader)
{
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    new bot=create_lobby_player("ReflexCore [BOT]",team);
#else
    new bot=create_lobby_player("ReflexCore",team);
#endif
    if (!bot) return false;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    owner_bots_commit_slot(bot);
#else
    g_reflex=bot;
    g_reflex_userid=get_user_userid(bot);
    g_reflex_serial=pev_serial(bot);
#endif
    g_leader_userid[bot]=leader;
    g_hold[bot]=g_roam[bot]=g_manual_follow[bot]=false;
    g_precision[bot]=g_precision[0];
    reset_actor_life(bot);
    return bot;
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

bool:visible_head(actor,id,const Float:eye[3],Float:point[3],trace)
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
            if(visible_hit(id,eye,point,trace,true,actor)) return true;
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

select_contact(const scope[ActorCueScope],CsTeams:team,const Float:eye[3],Float:now)
{
    new actor=scope[cue_slot];
    new trace=create_tr2(), Float:point[3], Float:selected_point[3], Float:best=99999.0;
    new selected, selected_userid, selected_life;
    for(new id=1;id<=get_maxplayers();id++){
        if(!known_enemy(id,team,actor)) continue;
        new userid=get_user_userid(id),life=g_player_life[id];
        if(userid<=0) continue;
        pev(id,pev_origin,point);
        new Float:dist=get_distance_f(eye,point);
        new bool:previous=contact_matches(scope,id,userid,life);
        if(dist>2048.0) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,g_yaw[actor]))>(previous ? 105.0 : 80.0)) continue;
        if(!visible_body(id,eye,point,trace,actor) || get_user_userid(id)!=userid || g_player_life[id]!=life) continue;
        new Float:score=dist*(previous ? 0.60 : 1.0);
        if(score<best){
            best=score;selected=id;
            selected_userid=userid;selected_life=life;
            copy_point(selected_point,point);
        }
    }
    free_tr2(trace);
    new change=update_visible_contact(scope,selected,selected_userid,selected_life,selected_point,now);
    if(change==contact_rejected) return;
    if(selected){
        remember_cue(actor,cue_seen,bearing(eye,selected_point),now,eye);
        g_visible_samples[actor]++;
    }
    if(change==contact_unchanged) return;

    g_burst[actor]=0;
    g_precision_lost_at[actor]=0.0;
    set_actor_phase_deadline(scope[cue_slot],scope[cue_userid],scope[cue_life],actor_tactics,0.0);
    if(change==contact_acquired){
        g_first_discharge[actor]=0.0;
        g_shot_at[actor]=floatmax(g_shot_at[actor],now+(g_precision[actor] ? 0.075 : 0.035));
        if(g_probe) server_print("Lobby actor acquired visible contact round=%d life=%d",g_round,g_player_life[actor]);
    }else if(g_plant_observed) g_defense_until[actor]=0.0;
}

bool:line_to(const Float:point[3],const Float:eye[3],actor)
{
    new trace=create_tr2(),Float:f;
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,actor,trace);
    get_tr2(trace,TR_flFraction,f);
    free_tr2(trace);
    return f>=0.985;
}

bool:known_bomb(actor,const Float:eye[3],Float:point[3])
{
    if(!g_plant_observed) return false;
    new entity=0,model[48];
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","grenade"))>0){
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_c4.mdl")) continue;
        pev(entity,pev_origin,point);point[2]+=18.0;
        if(entity==g_bomb_ent[actor] || (get_distance_f(eye,point)<1400.0 && line_to(point,eye,actor))){
            g_bomb_ent[actor]=entity;
            return true;
        }
    }
    g_bomb_ent[actor]=0;
    return false;
}

bool:leader_point(actor,CsTeams:team,Float:now,Float:goal[3])
{
    for(new id=1;id<=get_maxplayers();id++){
        if(!is_user_alive(id) || cs_get_user_team(id)!=team || get_user_userid(id)!=g_leader_userid[actor]) continue;
        if(pev(id,pev_movetype)!=MOVETYPE_WALK) break;
        if(g_trail_userid[actor]!=g_leader_userid[actor] || g_trail_life[actor]!=g_player_life[id]){
            g_anchor_valid[actor]=false;
            g_trail_count[actor]=0;
        }
        new Float:point[3],Float:eye[3];pev(id,pev_origin,point);eye_position(actor,eye);
        new bool:seen=line_to(point,eye,actor) && get_distance_f(point,eye)<=1600.0;
        if(seen && !(pev(id,pev_flags)&FL_ONGROUND)){
            // Project a visible jumping leader onto real standing support.
            new trace=create_tr2(), Float:floor[3],Float:normal[3],Float:f;
            copy_point(floor,point);floor[2]-=104.0;
            engfunc(EngFunc_TraceHull,point,floor,IGNORE_MONSTERS,HULL_HUMAN,id,trace);
            get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecPlaneNormal,normal);
            seen=f<1.0 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid) && normal[2]>=0.7;
            if(seen){get_tr2(trace,TR_vecEndPos,point);point[2]+=0.5;}
            free_tr2(trace);
        }
        if(seen){
            remember_cue(actor,cue_ally,bearing(eye,point),now);
            if(g_anchor_valid[actor] && get_distance_f(point,g_anchor[actor])>512.0) reset_reflex_route(actor);
            if(g_trail_userid[actor]!=g_leader_userid[actor] || g_trail_life[actor]!=g_player_life[id] ||
                (g_anchor_valid[actor] && get_distance_f(point,g_anchor[actor])>512.0)){
                g_trail_next[actor]=g_trail_count[actor]=0;
                g_trail_userid[actor]=g_leader_userid[actor];g_trail_life[actor]=g_player_life[id];
                g_leader_idle[actor]=now;
                copy_point(g_leader_sample[actor],point);
            }
            if(get_distance_f(point,g_leader_sample[actor])>=45.0){
                g_leader_idle[actor]=now;
                copy_point(g_leader_sample[actor],point);
            }
            new last=(g_trail_next[actor]+15)%16;
            if(!g_trail_count[actor] || get_distance_f(g_trail[actor][last],point)>48.0){
                copy_point(g_trail[actor][g_trail_next[actor]],point);
                g_trail_next[actor]=(g_trail_next[actor]+1)%16;
                g_trail_count[actor]=min(g_trail_count[actor]+1,16);
            }
            copy_point(g_anchor[actor],point);
            g_anchor_at[actor]=now;g_anchor_valid[actor]=true;
        }
        if(!g_anchor_valid[actor] || now-g_anchor_at[actor]>6.0) return false;
        copy_point(goal,g_anchor[actor]);
        return true;
    }
    g_anchor_valid[actor]=false;
    g_trail_count[actor]=0;
    return false;
}

bool:rejoin_trail(actor,const Float:origin[3])
{
    new trace=create_tr2(), bool:reachable=false;
    for(new n=1;n<=g_trail_count[actor];n++){
        new index=(g_trail_next[actor]+16-n)%16;
        new Float:d=get_distance_f(origin,g_trail[actor][index]);
        if(d<=32.0 || d>352.0 || !nav_walk(origin,g_trail[actor][index],trace)) continue;
        g_move_yaw[actor]=floatatan2(g_trail[actor][index][1]-origin[1],g_trail[actor][index][0]-origin[0],degrees);
        g_move_speed[actor]=180.0;
        reachable=true;
        break;
    }
    free_tr2(trace);
    return reachable;
}

bool:known_carrier(actor,CsTeams:team,const Float:eye[3],Float:point[3])
{
    if(team!=CS_TEAM_T || user_has_weapon(actor,CSW_C4)) return false;
    for(new id=1;id<=get_maxplayers();id++){
        if(id==actor || !is_user_alive(id) || cs_get_user_team(id)!=team || !user_has_weapon(id,CSW_C4)) continue;
        if(pev(id,pev_movetype)!=MOVETYPE_WALK || !(pev(id,pev_flags)&FL_ONGROUND)) continue;
        eye_position(id,point);
        if(get_distance_f(eye,point)<1300.0 && line_to(point,eye,actor)){
            pev(id,pev_origin,point);
            return true;
        }
    }
    return false;
}

bool:visible_drop_point(actor,entity,const Float:eye[3],const Float:point[3],trace)
{
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,actor,trace);
    new Float:f;get_tr2(trace,TR_flFraction,f);
    return !get_tr2(trace,TR_StartSolid) && (f==1.0 || get_tr2(trace,TR_pHit)==entity);
}

bool:known_drop(actor,const Float:eye[3],Float:point[3])
{
    new entity=0,model[48];
    while((entity=engfunc(EngFunc_FindEntityByString,entity,"classname","weaponbox"))>0){
        pev(entity,pev_model,model,charsmax(model));
        if(!equal(model,"models/w_backpack.mdl")) continue;
        pev(entity,pev_origin,point);
        if(get_distance_f(eye,point)>=800.0) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,g_yaw[actor]))>80.0) continue;
        new Float:low[3],Float:high[3],Float:center[3];
        pev(entity,pev_absmin,low);pev(entity,pev_absmax,high);
        for(new k=0;k<3;k++) center[k]=(low[k]+high[k])*0.5;
        new trace=create_tr2();
        new bool:seen=visible_drop_point(actor,entity,eye,center,trace) || visible_drop_point(actor,entity,eye,point,trace);
        free_tr2(trace);
        if(seen) return true;
    }
    return false;
}

bool:nearby_cover(const Float:origin[3],const Float:threat[3],contact,Float:result[3])
{
    new trace=create_tr2(), Float:node_eye[3], Float:distance,Float:best=99999.0;
    for(new n=0;n<g_nav_count;n++){
        distance=get_distance_f(origin,g_nav_node[n]);
        if(distance<64.0 || distance>300.0 || distance>=best || !nav_walk(origin,g_nav_node[n],trace)) continue;
        copy_point(node_eye,g_nav_node[n]);node_eye[2]+=20.0;
        if(!line_to(node_eye,threat,contact)){
            best=distance;copy_point(result,g_nav_node[n]);
        }
    }
    free_tr2(trace);
    return best<99999.0;
}

// Select an eye position with a view onto a mapped approach. Reuse it until
// the decision expires. Cover for reloading still uses its separate predicate.
defend_site(actor,const Float:origin[3],const Float:objective[3],Float:now,const Float:last_seen[3],Float:seen_at)
{
    if(now>=g_defense_until[actor]){
        new trace=create_tr2(), Float:eye[3], Float:point[3], Float:best=-99999.0;
        new bool:recent=g_plant_observed && seen_at>0.0 && now-seen_at<1.2;
        g_defense_seen_lane[actor]=false;
        // The current location and up to four nearby legal alternatives bound trace work.
        new positions[5], count=1;
        positions[0]=NAV_NONE;
        for(new n=0;n<g_nav_count && count<sizeof positions;n++){
            new Float:d=get_distance_f(origin,g_nav_node[n]);
            if(d<48.0 || d>256.0 || get_distance_f(objective,g_nav_node[n])>320.0 ||
                !nav_walk(origin,g_nav_node[n],trace)) continue;
            positions[count++]=n;
        }
        for(new k=0;k<count;k++){
            new Float:pos[3];
            if(positions[k]==NAV_NONE) copy_point(pos,origin);
            else copy_point(pos,g_nav_node[positions[k]]);
            copy_point(eye,pos);eye[2]+=18.0;
            new Float:seenDistance=nav_plane_distance(pos,last_seen);
            for(new lane=0;lane<g_nav_count;lane++){
                copy_point(point,g_nav_node[lane]);point[2]+=18.0;
                new Float:span=nav_plane_distance(pos,point);
                if(span<112.0 || span>550.0 || get_distance_f(objective,point)<112.0) continue;
                new Float:score=span-0.65*nav_plane_distance(pos,origin);
                new bool:seenLane=false;
                if(recent && seenDistance>=8.0){
                    // A unit-vector dot product of cos(45 degrees) bounds the
                    // observed bearing. The remembered point cannot authorize a shot.
                    new Float:alignment=((last_seen[0]-pos[0])*(point[0]-pos[0])+
                        (last_seen[1]-pos[1])*(point[1]-pos[1]))/(seenDistance*span);
                    seenLane=alignment>=0.707107;
                }
                if((g_defense_seen_lane[actor] && !seenLane) ||
                    (g_defense_seen_lane[actor]==seenLane && score<=best) || !line_to(point,eye,actor)) continue;
                best=score;copy_point(g_defense_position[actor],pos);copy_point(g_defense_lane[actor],point);
                g_defense_seen_lane[actor]=seenLane;
            }
        }
        free_tr2(trace);
        g_defense_until[actor]=recent ? seen_at+1.2 : now+3.0;
        if(best==-99999.0){
            // Uncovered graph area: retain the current heading and goal,
            // without treating the concealed objective as an observation lane.
            copy_point(g_defense_position[actor],origin);
            copy_point(g_defense_lane[actor],origin);
        }
    }
    if(nav_plane_distance(g_defense_lane[actor],g_defense_position[actor])<8.0){
        actor_reason(actor,"cover","no_visible_lane");return;
    }
    actor_reason(actor,"cover",g_defense_seen_lane[actor] ? "watch_last_seen_lane" : "watch_visible_lane");
    if(!nav_at(origin,g_defense_position[actor],24.0)){
        move_reflex_toward(actor,origin,g_defense_position[actor],now,24.0);
    }
    new Float:currentEye[3];eye_position(actor,currentEye);
    if(line_to(g_defense_lane[actor],currentEye,actor)){
        g_look_fixed[actor]=true;copy_point(g_look_point[actor],g_defense_lane[actor]);
    }
}

bool:pursue_drop(actor,const Float:origin[3],const Float:item[3],Float:now)
{
    if(now<g_drop_retry[actor]) return false;
    new Float:goal[3];copy_point(goal,item);
    goal[2]+=36.0; // Standing hull origin above the weaponbox ground position.
    new Float:distance=get_distance_f(origin,goal);
    if(!g_drop_start[actor] || distance+7.0<g_drop_best[actor]){
        g_drop_start[actor]=now;g_drop_best[actor]=distance;
    }else if(now-g_drop_start[actor]>2.0){
        g_drop_retry[actor]=now+4.0;g_drop_start[actor]=g_jump_until[actor]=0.0;reset_reflex_route(actor);
        return false;
    }
    new Float:rise=goal[2]-origin[2],Float:xy=nav_plane_distance(origin,goal);
    new bool:grounded=bool:(pev(actor,pev_flags)&FL_ONGROUND);
    if(grounded) g_jump_until[actor]=0.0;
    if(grounded && rise>18.0 && rise<=43.0 && xy>=12.0 && xy<=88.0){
        new tr=create_tr2(),Float:up[3],Float:across[3],Float:down[3],Float:f,Float:normal[3];
        copy_point(up,origin);up[2]+=45.0;
        copy_point(across,goal);across[2]=up[2];
        copy_point(down,across);down[2]-=52.0;
        new bool:jump=nav_hull(origin,up,tr) && nav_hull(up,across,tr);
        if(jump){
            engfunc(EngFunc_TraceHull,across,down,IGNORE_MONSTERS,HULL_HUMAN,actor,tr);
            new Float:landing[3];
            get_tr2(tr,TR_flFraction,f);get_tr2(tr,TR_vecPlaneNormal,normal);get_tr2(tr,TR_vecEndPos,landing);
            new Float:climb=landing[2]-origin[2];
            jump=f<1.0 && !get_tr2(tr,TR_StartSolid) && !get_tr2(tr,TR_AllSolid) && normal[2]>=0.7 &&
                climb>18.0 && climb<=43.0 && floatabs(landing[2]-goal[2])<=8.0;
        }
        free_tr2(tr);
        if(jump){
            g_jump_heading[actor]=floatatan2(goal[1]-origin[1],goal[0]-origin[0],degrees);
            g_jump_until[actor]=now+0.38;
        }
    }
    if(now<g_jump_until[actor]){
        g_move_yaw[actor]=g_jump_heading[actor];g_move_speed[actor]=200.0;
        actor_reason(actor,"objective","reachable_c4_ledge");return true;
    }
    actor_reason(actor,"objective","seen_dropped_c4");
    move_reflex_toward(actor,origin,goal,now);
    return true;
}

bool:site_target(actor,userid,life,round,const Float:origin[3],Float:goal[3])
{
    if(!route_matches(actor,userid,life)) return false;
    new a=g_nav_site[0],b=g_nav_site[1],site=g_actor_route[actor][route_objective_site];
    if(a<0 && b<0) return false;
    if(site==NAV_NONE){
        if(a<0) site=1;
        else if(b<0) site=0;
        else{
            new Float:da=get_distance_f(origin,g_nav_node[a]),Float:db=get_distance_f(origin,g_nav_node[b]);
            // Both corridors have comparable opening distances; alternate their load by round.
            if(floatmax(da,db)<=1.25*floatmin(da,db)) site=round%2;
            else site=db<da ? 1 : 0;
        }
        set_site_objective(actor,userid,life,site);
    }
    if(g_nav_site[site]<0) return false;
    copy_point(goal,g_nav_node[g_nav_site[site]]);
    return true;
}

tactical_goal(actor,CsTeams:team,const Float:origin[3],const Float:eye[3],Float:now,contact)
{
    g_move_speed[actor]=0.0;g_look_fixed[actor]=false;
    new userid=actor_userid(actor),life=g_player_life[actor];
    if(!route_matches(actor,userid,life)) return;
    new Float:goal[3],clip,reserve;
    get_user_weapon(actor,clip,reserve);
    if(contact && clip==0 && reserve>0 && !g_hold[actor] && nearby_cover(origin,g_actor_contact[actor][contact_point],contact,goal)){
        actor_reason(actor,"reload","reachable_cover");
        move_reflex_toward(actor,origin,goal,now);
        return;
    }
    if(contact){actor_reason(actor,"engage","visible_enemy");return;}
    if(now<g_scan_until[actor]){actor_reason(actor,"investigate","recent_damage");return;}
    if(g_hold[actor]){actor_reason(actor,"hold","operator_order");return;}
    if(g_plant_observed && team==CS_TEAM_CT && known_bomb(actor,eye,goal)){
        if(g_defuser>0 && g_defuser!=actor && is_user_alive(g_defuser) && g_player_life[g_defuser]==g_defuser_life
            && get_user_userid(g_defuser)==g_defuser_userid && pev_serial(g_defuser)==g_defuser_serial
            && get_ent_data(g_defuser,"CBasePlayer","m_bIsDefusing")){
            actor_reason(actor,"cover","teammate_defusing");
            g_look_fixed[actor]=true;copy_point(g_look_point[actor],goal);
            return;
        }
        new Float:remaining=get_cvar_float("mp_c4timer")-(now-g_planted_at);
        if(remaining < (cs_get_user_defuse(actor) ? 5.2 : 10.2)){
            actor_reason(actor,"cover","insufficient_defuse_time");
            return;
        }
        actor_reason(actor,"defuse","located_bomb");
        if(get_distance_f(eye,goal)>64.0){
            goal[2]+=12.0;
            if(!move_reflex_toward(actor,origin,goal,now)) actor_reason(actor,"defuse","unreachable");
        }else{g_look_fixed[actor]=true;copy_point(g_look_point[actor],goal);}
        return;
    }
    if(g_plant_observed && team==CS_TEAM_T && known_bomb(actor,eye,goal)){
        defend_site(actor,origin,goal,now,g_actor_contact[actor][contact_point],g_actor_contact[actor][contact_observed_at]);
        return;
    }
    if(team==CS_TEAM_T && !g_plant_observed && !user_has_weapon(actor,CSW_C4) && known_drop(actor,eye,goal)){
        remember_cue(actor,cue_drop,bearing(eye,goal),now);
        if(pursue_drop(actor,origin,goal,now)) return;
    }else{
        g_drop_start[actor]=g_jump_until[actor]=0.0;
    }
    if(!g_manual_follow[actor] && !g_plant_observed && known_carrier(actor,team,eye,goal)){
        new Float:spacing=get_distance_f(origin,goal);
        if(spacing>155.0) g_following[actor]=true;
        else if(spacing<100.0) g_following[actor]=false;
        actor_reason(actor,"objective","escort_visible_carrier");
        if(g_following[actor] && !move_reflex_toward(actor,origin,goal,now,95.0)) actor_reason(actor,"regroup","unreachable_carrier");
        return;
    }
    if(team==CS_TEAM_T && !g_manual_follow[actor] && !g_plant_observed && user_has_weapon(actor,CSW_C4)
        && (cs_get_user_mapzones(actor)&CS_MAPZONE_BOMBTARGET)){
        actor_reason(actor,"plant","inside_plant_zone");return;
    }
    if(!g_roam[actor] && leader_point(actor,team,now,goal) && (!g_actor_route[actor][route_objective_approaching] || g_manual_follow[actor])){
        new Float:distance=get_distance_f(origin,goal);
        if(distance<100.0) g_following[actor]=false;
        if(distance>155.0) g_following[actor]=true;
        if(g_following[actor]){
            if(move_reflex_toward(actor,origin,goal,now,95.0)){
                actor_reason(actor,"follow","reachable_anchor");return;
            }
            if(rejoin_trail(actor,origin)){
                actor_reason(actor,"regroup","reachable_leader_trail");return;
            }
            if(g_manual_follow[actor]){actor_reason(actor,"regroup","unreachable_anchor");return;}
        }else if(g_manual_follow[actor] || now-g_leader_idle[actor]<2.5){
            actor_reason(actor,"follow","spacing");return;
        }
    }
    else if(g_manual_follow[actor] && g_trail_count[actor] && now-g_anchor_at[actor]<=12.0 && rejoin_trail(actor,origin)){
        actor_reason(actor,"regroup","last_observed_trail");return;
    }
    actor_reason(actor,"objective",g_plant_observed ? "searching_sites" : "approach_site");
    if(!site_target(actor,userid,life,g_round,origin,goal)){actor_reason(actor,"objective","map_route_unavailable");return;}
    if(now<g_actor_route[actor][route_objective_retry]){actor_reason(actor,"objective","route_recovery");return;}
    g_actor_route[actor][route_objective_approaching]=true;
    if(nav_at(origin,goal,22.0)){
        if((g_plant_observed || team==CS_TEAM_T) && retry_site_objective(actor,userid,life,now,true)){
            reset_reflex_route(actor);
            return;
        }
        defend_site(actor,origin,goal,now,g_actor_contact[actor][contact_point],g_actor_contact[actor][contact_observed_at]);
        return;
    }
    if(move_reflex_toward(actor,origin,goal,now)){
        if(g_move_speed[actor]<=0.0 || !site_motion_stalled(actor,userid,life,g_actor_route[actor][route_objective_site],origin,now)){
            g_actor_route[actor][route_objective_failures]=0;
            return;
        }
        actor_reason(actor,"objective","site_motion_stalled");
        g_move_speed[actor]=0.0;
    }else{
        new result=nav_result(actor,userid,life);
        actor_reason(actor,"objective",result==nav_unavailable ? "unreachable_site" : "route_recovery");
        if(result!=nav_unavailable || ++g_actor_route[actor][route_objective_failures]<3) return;
    }
    retry_site_objective(actor,userid,life,now,false);
    reset_site_watch(actor,userid,life);
    reset_reflex_route(actor);
}

buy_actor(actor,CsTeams:team,Float:now)
{
    if(g_buy_attempts[actor]>=4 || now<g_next_buy[actor] || !cs_get_user_buyzone(actor)) return;
    new rifle=team==CS_TEAM_T ? CSW_AK47 : CSW_M4A1;
    if(!user_has_weapon(actor,rifle)){
        amxclient_cmd(actor,team==CS_TEAM_T ? "ak47" : "m4a1");
        if(user_has_weapon(actor,rifle)){
            amxclient_cmd(actor,"primammo");
            engclient_cmd(actor,team==CS_TEAM_T ? "weapon_ak47" : "weapon_m4a1");
            server_print("Lobby Reflex rifle purchase confirmed");
        }
    }
    if(cs_get_user_armor(actor)<100) amxclient_cmd(actor,"vesthelm");
    if(team==CS_TEAM_CT && !cs_get_user_defuse(actor)) amxclient_cmd(actor,"defuser");
    g_buy_attempts[actor]++;g_next_buy[actor]=now+0.6;
}

switch_combat_weapon(actor)
{
    if(user_has_weapon(actor,CSW_AK47)) engclient_cmd(actor,"weapon_ak47");
    else if(user_has_weapon(actor,CSW_M4A1)) engclient_cmd(actor,"weapon_m4a1");
    else if(user_has_weapon(actor,CSW_USP)) engclient_cmd(actor,"weapon_usp");
    else if(user_has_weapon(actor,CSW_GLOCK18)) engclient_cmd(actor,"weapon_glock18");
}

public lobby_tick()
{
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!g_owner_bots_enabled) return;
    for(new actor=1;actor<=get_maxplayers();actor++){
        if(owned_actor(actor) && is_user_alive(actor)) tick_actor(actor);
    }
#else
    if(owned_reflex() && is_user_alive(g_reflex)) tick_actor(g_reflex);
#endif
}

tick_actor(actor)
{
    new CsTeams:team=cs_get_user_team(actor);
    if(team!=CS_TEAM_CT && team!=CS_TEAM_T) return;
    new scope[ActorCueScope];
    actor_cue_scope(actor,scope,team);
    if(!set_cue_scope(scope)) return;
    new userid=scope[cue_userid],life=scope[cue_life];
    new Float:now=get_gametime(),Float:tick_interval;
    if(!begin_actor_tick(actor,userid,life,now,tick_interval)) return;
    new Float:dt=floatmin(tick_interval,0.05);
    buy_actor(actor,team,now);
    if(!current_actor_life(actor,userid,life,team)) return;
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(g_frozen) return;
#else
    if(g_frozen || !lobby_is_local()) return;
#endif
    new Float:origin[3],Float:eye[3],Float:target[3],Float:punch[3],Float:velocity[3],Float:angles[3];
    pev(actor,pev_origin,origin);eye_position(actor,eye);
    sample_actor_motion(actor,origin,tick_interval,now);
    if(actor_phase_due(actor,userid,life,actor_perception,now)){
        select_contact(scope,team,eye,now);
        set_actor_phase_deadline(actor,userid,life,actor_perception,now+0.045);
    }
    new contact=g_actor_contact[actor][contact_target];
    new bool:current_contact=known_enemy(contact,team,actor) &&
        contact_matches(scope,contact,get_user_userid(contact),g_player_life[contact]);
    if(actor_phase_due(actor,userid,life,actor_tactics,now)){
        if(actor==g_reflex) update_approach(origin,now,current_contact ? contact : 0);
        tactical_goal(actor,team,origin,eye,now,current_contact ? contact : 0);
        set_actor_phase_deadline(actor,userid,life,actor_tactics,now+0.13);
        if(!g_travel_reported[actor] && get_distance_f(origin,g_spawn_origin[actor])>160.0){
            g_travel_reported[actor]=true;server_print("Lobby Reflex patrol displacement exceeded 160 units");
        }
    }
    new buttons,clip,reserve,Float:desired_yaw=g_yaw[actor],Float:desired_pitch=0.0;
    new weapon=get_user_weapon(actor,clip,reserve);
    new active_item=get_ent_data_entity(actor,"CBasePlayer","m_pActiveItem");
    if(pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon) clip=cs_get_weapon_ammo(active_item);
    else active_item=0;
    if(weapon!=g_last_weapon[actor]){g_last_weapon[actor]=weapon;g_burst[actor]=0;g_shot_at[actor]=now+0.16;}
    new bool:combat=false, bool:aim_eligible=false;
    new trace=create_tr2();
    new Float:seen_at=g_actor_contact[actor][contact_observed_at];
    if(current_contact && seen_at<=now && now-seen_at<0.26){
        combat=visible_body(contact,eye,target,trace,actor);
        aim_eligible=combat;
        if(combat && g_precision[actor]){
            new Float:head[3];
            aim_eligible=visible_head(actor,contact,eye,head,trace);
            if(aim_eligible) copy_point(target,head);
        }
    }
    if(combat && g_precision[actor] && !aim_eligible){
        if(g_precision_lost_at[actor]==0.0) g_precision_lost_at[actor]=now;
    }else g_precision_lost_at[actor]=0.0;
    if(g_probe && contact){
        if(combat) g_probe_contact_ticks[actor]++;
        else g_probe_lost_contact[actor]++;
    }
    new bool:watch_point=g_look_fixed[actor];
    new heard=-1, sound_sector;
    if(!combat && !equal(g_goal[actor],"defuse") && !equal(g_goal[actor],"plant")) heard=use_heard_sector(scope,now,sound_sector);
    if(combat) copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"contact");
    else if(heard>=0){
        watch_point=false;
        desired_yaw=45.0*float(sound_sector);
        copy(g_camera_intent[actor],charsmax(g_camera_intent[]),heard==cue_shot ? "heard_shot" : "heard_step");
    }
    else if(watch_point) copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"objective");
    else if(now<g_scan_until[actor]){
        desired_yaw=g_scan_yaw[actor]+(g_scan_until[actor]-now>0.40 ? 78.0 : -106.0);
        copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"investigate");
    }else if(seen_at>0.0 && now-seen_at<1.2){
        desired_yaw=floatatan2(g_actor_contact[actor][contact_point][1]-eye[1],g_actor_contact[actor][contact_point][0]-eye[0],degrees);
        copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"last_seen");
    }else if(g_move_speed[actor]>0.0){
        desired_yaw=g_move_yaw[actor];
        copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"movement");
    }else if(idle_cue_yaw(actor,eye,now,desired_yaw)){
        copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"memory_cue");
    }else copy(g_camera_intent[actor],charsmax(g_camera_intent[]),"idle");
    if(!combat && watch_point) copy_point(target,g_look_point[actor]);
    if(combat || watch_point){
        new Float:dx=target[0]-eye[0],Float:dy=target[1]-eye[1];
        new Float:horizontal=floatsqroot(dx*dx+dy*dy);
        if(horizontal>=8.0){
            desired_yaw=floatatan2(dy,dx,degrees);
            desired_pitch=floatclamp(-floatatan2(target[2]-eye[2],horizontal,degrees),-67.0,67.0);
            if(combat){
                pev(actor,pev_punchangle,punch);
                desired_pitch-=punch[0];
                desired_yaw-=punch[1];
            }
        }
    }
    g_yaw[actor]=turn_axis(g_yaw[actor],desired_yaw,g_yaw_velocity[actor],dt,combat && !g_precision[actor] ? 595.0 : 360.0);
    g_yaw[actor]=angle_delta(g_yaw[actor],0.0);
    g_pitch[actor]=floatclamp(turn_axis(g_pitch[actor],desired_pitch,g_pitch_velocity[actor],dt,250.0),-72.0,72.0);
    angles[0]=g_pitch[actor];angles[1]=g_yaw[actor];
    if(equal(g_goal[actor],"plant") && !combat){
        if(weapon==CSW_C4) buttons|=IN_ATTACK;
        else engclient_cmd(actor,"weapon_c4");
    }else if(equal(g_goal[actor],"defuse") && g_look_fixed[actor] && !combat && floatabs(angle_delta(g_yaw[actor],desired_yaw))<18.0){
        buttons|=IN_USE;
    }else if((weapon==CSW_C4 && (combat || g_plant_observed)) || (combat && weapon==CSW_KNIFE)) switch_combat_weapon(actor);
    else if(weapon>0 && weapon!=CSW_KNIFE && clip==0 && reserve>0 && now>=g_reload_at[actor]){
        buttons|=IN_RELOAD;g_reload_at[actor]=now+0.55;
    }else if(combat && clip==0 && reserve==0 && weapon!=CSW_KNIFE){
        if(weapon!=CSW_USP && user_has_weapon(actor,CSW_USP)) engclient_cmd(actor,"weapon_usp");
        else if(weapon!=CSW_GLOCK18 && user_has_weapon(actor,CSW_GLOCK18)) engclient_cmd(actor,"weapon_glock18");
    }else if(combat && active_item && clip>0 && weapon!=CSW_KNIFE && now>=g_shot_at[actor]){
        if(g_probe) g_probe_ready_ticks[actor]++;
        pev(actor,pev_velocity,velocity);
        if(aim_eligible && vector_length(velocity)<(g_precision[actor] ? 32.0 : 84.0)
            && floatabs(angle_delta(g_yaw[actor],desired_yaw))<(g_precision[actor] ? 1.8 : 4.5)
            && floatabs(angle_delta(g_pitch[actor],desired_pitch))<(g_precision[actor] ? 1.8 : 4.5)){
            new Float:actual[3],Float:direction[3],Float:line[3];
            actual[0]=angles[0]+punch[0];actual[1]=angles[1]+punch[1];
            engfunc(EngFunc_MakeVectors,actual);global_get(glb_v_forward,direction);
            for(new k=0;k<3;k++) line[k]=eye[k]+direction[k]*2300.0;
            if(visible_hit(contact,eye,line,trace,g_precision[actor],actor)) buttons|=IN_ATTACK;
        }
        if(g_probe && !(buttons&IN_ATTACK)) g_probe_aim_refused[actor]++;
    }
    new Float:speed=g_move_speed[actor], Float:motor_heading=g_move_yaw[actor];
    if(!combat && !g_hold[actor] && equal(g_reason[actor],"reachable_c4_ledge") && now<g_jump_until[actor]){
        motor_heading=g_jump_heading[actor];speed=200.0;
        if(now>=g_next_jump[actor] && (pev(actor,pev_flags)&FL_ONGROUND)){
            buttons|=IN_JUMP;g_next_jump[actor]=now+0.85;
        }
    }
    if(combat && !equal(g_goal[actor],"reload")){
        speed=0.0;
        pev(actor,pev_velocity,velocity);
        new Float:ground_speed=floatsqroot(velocity[0]*velocity[0]+velocity[1]*velocity[1]);
        if(ground_speed>65.0 && (pev(actor,pev_flags)&FL_ONGROUND)){
            motor_heading=floatatan2(-velocity[1],-velocity[0],degrees);
            speed=floatmin(ground_speed*0.8,175.0);
        }
    }
    if(g_precision_lost_at[actor]>0.0 && now-g_precision_lost_at[actor]>=0.45 && !g_hold[actor]){
        new Float:lateral[3], Float:heading=desired_yaw+(floatround((now-g_precision_lost_at[actor])/0.8,floatround_floor)%2 ? 90.0 : -90.0);
        copy_point(lateral,origin);
        lateral[0]+=54.0*floatcos(heading,degrees);
        lateral[1]+=54.0*floatsin(heading,degrees);
        if(nav_walk(origin,lateral,trace)){motor_heading=heading;speed=130.0;}
    }
    free_tr2(trace);
    new Float:delta=angle_delta(motor_heading,g_yaw[actor]);
    // Both paths use the owned fake client. Release GoldSrc's spawn-angle
    // correction before submitting the first view managed by this controller.
    if(g_frozen || scope[cue_round]!=g_round || !current_actor_life(actor,userid,life,team)) return;
    if(g_round_ready>0.0 && speed>0.0 && g_first_move[actor]==0.0) g_first_move[actor]=now;
    if(pev(actor,pev_fixangle)==1) set_pev(actor,pev_fixangle,0);
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
    // Sample the first issued graph step, including an unchanged or worse distance.
    new move_seq, node=g_lr_primary-1, before;
    if(g_lr_in_flight && g_lr_seq!=g_last_move_witness && actor==g_reflex && userid==g_lr_actor && approach_life_matches()
        && g_lr_alternate>0 && node>=0 && node<g_nav_count && learning_mode()==LEARN_OBSERVE
        && equal(g_reason[actor],"approach_site") && !combat && !buttons && speed>0.0
        && speed==g_move_speed[actor] && motor_heading==g_move_yaw[actor]
        && g_actor_route[actor][route_last_tick]==now && !g_actor_route[actor][route_direct]
        && g_actor_route[actor][route_result]==nav_moving && g_actor_route[actor][route_cursor]>0
        && g_actor_path[actor][g_actor_route[actor][route_cursor]-1]==node && (get_cvar_num("mp_logdetail")&3)){
        move_seq=g_lr_seq;
        g_last_move_witness=move_seq;
        new Float:observed[3];
        pev(actor,pev_origin,observed);
        before=floatround(nav_plane_distance(observed,g_nav_node[node])*10.0);
    }
#endif
    engfunc(EngFunc_RunPlayerMove,actor,angles,floatcos(delta,degrees)*speed,
        -floatsin(delta,degrees)*speed,0.0,buttons,0,clamp(floatround(dt*1000.0),1,50));
    if(g_frozen || scope[cue_round]!=g_round || !current_actor_life(actor,userid,life,team)) return;
#if !defined REFLEXCORE_OWNER_BOTS_BUILD
    if(move_seq && g_lr_in_flight && move_seq==g_lr_seq && approach_life_matches()){
        new Float:observed[3];
        pev(actor,pev_origin,observed);
        log_message("RC_APPROACH_MOVE %s %d %d %d %d %d %d %d %d",g_lr_session,g_round,life,
            userid,move_seq,g_lr_primary,g_lr_alternate,before,floatround(nav_plane_distance(observed,g_nav_node[node])*10.0));
    }
#endif
    if((buttons&IN_ATTACK) && active_item && weapon!=CSW_C4){
        if(g_probe) g_probe_fire_requests[actor]++;
        new after=pev_valid(active_item)==2 && cs_get_weapon_id(active_item)==weapon ? cs_get_weapon_ammo(active_item) : -1;
        if(after>=0 && clip>after){
            g_clip_decrements[actor]+=clip-after;
            if(g_actor_contact[actor][contact_acquired_at]>0.0 && g_first_discharge[actor]==0.0) g_first_discharge[actor]=now;
            g_burst[actor]++;
            new bool:rifle=weapon==CSW_AK47 || weapon==CSW_M4A1;
            new Float:distance=get_distance_f(eye,target);
            if(g_precision[actor] || !rifle || distance>450.0 || g_burst[actor]>=2){
                g_shot_at[actor]=now+(g_precision[actor] ? 0.30 : 0.21);g_burst[actor]=0;
            }else g_shot_at[actor]=now+0.105;
        }
    }
}

// A damage notification is an event worth checking immediately. It never
// publishes the attacker's hidden coordinates or bypasses a current hit trace.
bool:current_actor_life(actor,userid,life,CsTeams:team)
{
    return owned_actor(actor) && actor_userid(actor)==userid &&
        g_player_life[actor]==life && is_user_alive(actor) && cs_get_user_team(actor)==team;
}

public actor_under_fire(victim,inflictor,attacker,Float:damage,damageType)
{
    if(!owned_actor(victim) || !is_user_alive(victim) || attacker>get_maxplayers()
        || damage<=0.0 || !known_enemy(attacker,cs_get_user_team(victim),victim)) return;
    new Float:now=get_gametime();
    g_damage_at[victim]=now;
    remember_cue(victim,cue_damage,-1,now);
    refresh_reflex_perception_and_tactics(victim);
    new scope[ActorCueScope];
    actor_cue_scope(victim,scope,cs_get_user_team(victim));
    if((!cue_scope_matches(scope) || !g_actor_contact[victim][contact_target]) && now>=g_scan_until[victim]){
        // Damage reveals that this actor was hit. It does not disclose where the attacker is.
        g_scan_yaw[victim]=g_yaw[victim];
        g_scan_until[victim]=now+0.85;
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
    if(owned_actor(attacker) && damage>0.0 && known_enemy(victim,cs_get_user_team(attacker),attacker)){
        if(g_probe) g_probe_hits[attacker]++;
        new head=get_tr2(trace,TR_iHitgroup)==HIT_HEAD;
        copy(g_last[attacker],charsmax(g_last[]),head ? "head_hit" : "hit");
        if(g_probe) server_print("Lobby actor trace round=%d life=%d hitgroup=%d",g_round,g_player_life[attacker],get_tr2(trace,TR_iHitgroup));
    }
}

public bomb_planting(planter)
{
    if(owned_actor(planter)) copy(g_last[planter],charsmax(g_last[]),"plant_started");
}
public bomb_planted(planter)
{
    g_plant_observed=true;
    g_planted_at=get_gametime();
    clear_bomb_observations();
    copy(g_bomb,charsmax(g_bomb),"planted");
    for(new actor=1;actor<=get_maxplayers();actor++){
        if(!owned_actor(actor)) continue;
        set_site_objective(actor,actor_userid(actor),g_player_life[actor],NAV_NONE);
        if(is_user_alive(actor)) remember_cue(actor,cue_plant,-1,g_planted_at);
    }
    if(owned_actor(planter)){
        copy(g_last[planter],charsmax(g_last[]),"plant_confirmed");
        new Float:eye[3],Float:point[3];
        eye_position(planter,eye);
        known_bomb(planter,eye,point);
    }
}

clear_bomb_observations()
{
    arrayset(g_bomb_ent,0,sizeof g_bomb_ent);
}

public bomb_defusing(defuser)
{
    if(defuser<1 || defuser>get_maxplayers()) return;
    g_defuser=defuser;g_defuser_life=g_player_life[defuser];
    g_defuser_userid=get_user_userid(defuser);g_defuser_serial=pev_serial(defuser);
    copy(g_bomb,charsmax(g_bomb),"defusing");
    if(owned_actor(defuser)) copy(g_last[defuser],charsmax(g_last[]),"defuse_started");
}
public bomb_defused(defuser)
{
    g_plant_observed=false;g_defuser=0;
    clear_bomb_observations();
    copy(g_bomb,charsmax(g_bomb),"defused");
    if(owned_actor(defuser)) copy(g_last[defuser],charsmax(g_last[]),"defuse_confirmed");
}
public bomb_explode(planter,defuser)
{
    g_plant_observed=false;g_defuser=0;
    clear_bomb_observations();
    copy(g_bomb,charsmax(g_bomb),"exploded");
}
public actor_bomb_drop(){if(!g_plant_observed) copy(g_bomb,charsmax(g_bomb),"dropped");}
public actor_bomb_pickup(){if(!g_plant_observed) copy(g_bomb,charsmax(g_bomb),"carried");}
public actor_new_round()
{
    cancel_approach(lr_life_ended);
    g_round++;
    g_round_ready=0.0;g_frozen=true;g_plant_observed=false;g_defuser=0;
    clear_bomb_observations();
    copy(g_bomb,charsmax(g_bomb),"unknown");
    for(new actor=1;actor<=get_maxplayers();actor++)
        if(owned_actor(actor)) reset_actor_life(actor);
}
public actor_live_round()
{
    g_round_ready=get_gametime();
    for(new actor=1;actor<=get_maxplayers();actor++)
        refresh_reflex_perception_and_tactics(actor);
    g_frozen=false;
}
public actor_death(id)
{
    pilot_death(id);
    if(owned_actor(id)){
        if(g_probe) server_print("Lobby life ended: visible=%d rounds_executed=%d",g_visible_samples[id],g_clip_decrements[id]);
        reset_actor_life(id);
        actor_reason(id,"hold","actor_dead");
    }
}
