// One second-resolution history per channel. Multiple events in a second
// coalesce to the latest bearing. Bearings use eight sectors; -1 means unknown.
// Only the short-lived camera cue below can affect motor intent.
enum { cue_seen, cue_shot, cue_step, cue_damage, cue_ally, cue_drop, cue_plant, cue_count };
#define HISTORY_SECONDS 300
new g_history[cue_count][HISTORY_SECONDS+1], g_cues[cue_count];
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

reset_actor_senses()
{
    for(new kind=0;kind<cue_count;kind++){
        arrayset(g_history[kind],0,HISTORY_SECONDS+1);
        g_cues[kind]=0;
    }
    g_audio_at=g_first_displacement=g_idle_time=g_max_tick=0.0;
    g_ticks=g_slow_ticks=0;
    g_audio_lag=-1;
}

remember_cue(kind,sector,Float:now)
{
    new second=floatround(now,floatround_floor), slot=second%(HISTORY_SECONDS+1);
    if((g_history[kind][slot]>>4)!=second+1) g_cues[kind]++;
    g_history[kind][slot]=((second+1)<<4)|(sector+1);
}

// Return -2 for an absent/overwritten bucket. -1 is an observed event with
// no directional evidence, e.g. taking damage.
recall_cue(kind,second,now)
{
    if(second<0 || second>now || now-second>HISTORY_SECONDS) return -2;
    new entry=g_history[kind][second%(HISTORY_SECONDS+1)];
    return (entry>>4)==second+1 ? (entry&15)-1 : -2;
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
    remember_cue(kind,sector,now);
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
    fprintf(status,"seen_s=%d^nshot_cue_s=%d^nstep_cue_s=%d^naudio_motor_ms=%d^n",
        g_cues[cue_seen],g_cues[cue_shot],g_cues[cue_step],g_audio_lag);
    new second=floatround(get_gametime(),floatround_floor);
    fprintf(status,"seen_sector_240s_ago=%d^n",recall_cue(cue_seen,second-240,second));
}
