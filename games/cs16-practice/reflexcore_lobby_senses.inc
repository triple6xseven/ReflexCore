#include "reflexcore_lobby_cue_history.inc"
new Float:g_audio_at, Float:g_audio_yaw, g_audio_kind, g_audio_lag;
new Float:g_first_displacement, Float:g_idle_time, Float:g_max_tick;
new g_ticks, g_slow_ticks;
new g_shot_events[7];

public plugin_precache()
{
    // Admit only recognized firearm playback events. Reload, dry-fire and
    // other events must not produce a new observation.
    static const events[][]={"events/ak47.sc","events/m4a1.sc","events/glock18.sc",
        "events/usp.sc","events/deagle.sc","events/awp.sc","events/scout.sc"};
    for(new n=0;n<sizeof events;n++)
        g_shot_events[n]=engfunc(EngFunc_PrecacheEvent,1,events[n]);
}

register_actor_senses()
{
    register_forward(FM_PlaybackEvent,"actor_playback",1);
    register_forward(FM_EmitSound,"actor_sound",1);
}

actor_cue_scope(scope[ActorCueScope],CsTeams:team)
{
    scope[cue_slot]=g_reflex;
    scope[cue_userid]=g_reflex_userid;
    scope[cue_life]=g_player_life[g_reflex];
    scope[cue_round]=g_round;
    scope[cue_team]=_:team;
}

reset_actor_senses()
{
    // A respawn can relocate the observer. Keep the same round's archive,
    // but no observation from the previous life may steer the new one.
    if(owned_reflex()){
        new scope[ActorCueScope];
        actor_cue_scope(scope,cs_get_user_team(g_reflex));
        reset_cue_life(scope);
    }
    g_audio_at=g_first_displacement=g_idle_time=g_max_tick=0.0;
    g_ticks=g_slow_ticks=0;
    g_audio_lag=-1;
}

remember_cue(kind,sector,Float:now,const Float:eye[3]={0.0,0.0,0.0})
{
    new scope[ActorCueScope];
    actor_cue_scope(scope,cs_get_user_team(g_reflex));
    record_cue_second(scope,kind,sector,floatround(now,floatround_floor),eye);
}

bool:idle_cue_yaw(const Float:eye[3],Float:now,&Float:yaw)
{
    new scope[ActorCueScope],Float:anchor[3];
    actor_cue_scope(scope,cs_get_user_team(g_reflex));
    new sector=idle_cue_sector(scope,floatround(now,floatround_floor),anchor);
    if(sector<0 || get_distance_f(eye,anchor)>64.0) return false;
    yaw=float(sector)*45.0;
    return true;
}

bearing(const Float:eye[3],const Float:point[3])
{
    new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
    return (floatround(yaw/45.0)+8)%8;
}

// Sensor boundary: approximate local audibility conservatively. Accept only
// emitted, nearby, unobstructed events. No actor identity, team, range or
// coordinates cross into the camera policy. A sound never authorizes attack.
hear_event(kind,source,Float:radius)
{
    if(g_frozen || !owned_reflex() || !is_user_alive(g_reflex) ||
       source==g_reflex || source<1 || source>get_maxplayers() || !is_user_alive(source)) return;
    new Float:eye[3],Float:point[3];
    eye_position(g_reflex,eye);
    pev(source,pev_origin,point);
    if(get_distance_f(eye,point)>radius || nav_plane_distance(eye,point)<8.0) return;
    new trace=create_tr2(), Float:fraction;
    engfunc(EngFunc_TraceLine,eye,point,IGNORE_MONSTERS,g_reflex,trace);
    get_tr2(trace,TR_flFraction,fraction);
    new bool:clear=fraction>=1.0 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid);
    free_tr2(trace);
    if(!clear) return;
    new Float:now=get_gametime(), sector=bearing(eye,point);
    new scope[ActorCueScope];
    actor_cue_scope(scope,cs_get_user_team(g_reflex));
    set_cue_scope(scope);
    record_cue_second(scope,kind,sector,floatround(now,floatround_floor),eye);
    if(g_audio_at>0.0 && now-g_audio_at<0.55) return;
    g_audio_at=now;
    g_audio_kind=kind;
    g_audio_yaw=45.0*float(sector);
    g_audio_lag=-1;
    g_perception_at=0.0;
}

public actor_playback(flags,source,index,Float:delay)
{
    if(!index || delay>0.0 || (flags & (FEV_HOSTONLY|FEV_CLIENT))) return FMRES_IGNORED;
    for(new n=0;n<sizeof g_shot_events;n++){
        if(index!=g_shot_events[n]) continue;
        hear_event(cue_shot,source,384.0);
        break;
    }
    return FMRES_IGNORED;
}

public actor_sound(source,channel,const sample[],Float:volume,Float:attenuation,flags,pitch)
{
    if((flags & (SND_STOP|SND_CHANGE_VOL|SND_CHANGE_PITCH)) || volume<=0.0 ||
        attenuation<=0.0 || !equal(sample,"player/pl_",10)) return FMRES_IGNORED;
    if(equal(sample[10],"step",4) || equal(sample[10],"metal",5) || equal(sample[10],"dirt",4) ||
        equal(sample[10],"tile",4) || equal(sample[10],"grate",5) || equal(sample[10],"wood",4))
        hear_event(cue_step,source,240.0*floatmin(1.0,volume/attenuation));
    return FMRES_IGNORED;
}

sample_actor_motion(const Float:origin[3],Float:dt,Float:now)
{
    g_ticks++;
    if(dt>0.05) g_slow_ticks++;
    g_max_tick=floatmax(g_max_tick,dt);
    if(g_first_displacement==0.0 && get_distance_f(origin,g_spawn_origin)>=24.0)
        g_first_displacement=now;
    new Float:v[3];
    pev(g_reflex,pev_velocity,v);
    if(vector_length(v)<8.0) g_idle_time+=dt;
}

write_actor_observations(status)
{
    if(!owned_reflex() || !is_user_alive(g_reflex)) return;
    new Float:p[3],Float:a[3];
    pev(g_reflex,pev_origin,p);
    pev(g_reflex,pev_v_angle,a);
    fprintf(status,"actor_userid=%d^nactor_pose=%d,%d,%d,%d^n",g_reflex_userid,
        floatround(p[0]),floatround(p[1]),floatround(p[2]),floatround(a[1]));
    fprintf(status,"ticks=%d^nslow_ticks=%d^ntick_max_ms=%d^nstationary_ms=%d^nmove_24_ms=%d^n",
        g_ticks,g_slow_ticks,floatround(g_max_tick*1000.0),floatround(g_idle_time*1000.0),
        g_round_ready>0.0 && g_first_displacement>=g_round_ready ?
            floatround((g_first_displacement-g_round_ready)*1000.0) : -1);
    new scope[ActorCueScope];
    actor_cue_scope(scope,cs_get_user_team(g_reflex));
    fprintf(status,"seen_s=%d^nshot_cue_s=%d^nstep_cue_s=%d^naudio_motor_ms=%d^n",
        cue_seconds(scope,cue_seen),cue_seconds(scope,cue_shot),cue_seconds(scope,cue_step),g_audio_lag);
    new second=floatround(get_gametime(),floatround_floor);
    fprintf(status,"seen_sector_240s_ago=%d^n",recall_cue(scope,cue_seen,second-240,second));
}
