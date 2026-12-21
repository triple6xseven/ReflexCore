// Staged only in the owned probe. The production motor executes both arms.
new const ro_arms[]={0,1,1,0};
new const Float:ro_start[3]={-832.0,-800.0,164.1};
new const Float:ro_nodes[3][3]={{-682.0,-800.0,164.1},{-722.0,-690.0,164.1},{-722.0,-910.0,167.45}};
new const Float:ro_goal[3]={-572.0,-845.0,164.1},Float:ro_wall[3]={-752.0,-800.0,164.1};
new ro_trial,ro_phase,ro_entity,ro_entity_serial,ro_round,ro_life,ro_userid,ro_serial,ro_choice;
new Float:ro_opened,Float:ro_blocked;
new bool:ro_motor,bool:ro_started,bool:ro_initial_motor,bool:ro_diagnostic;
new bool:ro_braking, bool:ro_sample;
new ro_motor_samples;
new Float:ro_sample_after;

recovery_probe_round()
{
    g_hold[g_reflex]=true;ro_phase=0;ro_choice=-1;ro_motor=ro_initial_motor=false;
    ro_round=ro_life=0;
    ro_braking=ro_sample=false;ro_motor_samples=0;ro_sample_after=0.0;
    ro_opened=get_gametime();
    server_cmd("sv_restart 1");
}

public recovery_obstruction()
{
    new map[32];get_mapname(map,charsmax(map));
    if(ro_started || !lobby_is_local() || get_playersnum()!=0 ||
        !equal(map,"de_dust2") || learning_mode()!=LEARN_OFF ||
        !learning_hash(g_lr_session,32)) return PLUGIN_HANDLED;
    if(!join_reflex(_:CS_TEAM_T,0)){
        log_message("RC_ROD_REFUSED %s spawn_failed",g_lr_session);
        return PLUGIN_HANDLED;
    }
    ro_userid=g_reflex_userid;ro_serial=g_reflex_serial;
    ro_started=true;
    server_cmd("yb add 2 0 2 1 Practice-CT");
    set_cvar_num("yb_stop_bots",1);
    recovery_probe_round();
    set_task(0.10,"recovery_probe_observe",13521,"",0,"b");
    return PLUGIN_HANDLED;
}

bool:recovery_probe_identity()
{
    return owned_reflex() && g_reflex_serial==ro_serial && is_user_alive(g_reflex) && g_round==ro_round &&
        route_matches(g_reflex,ro_userid,ro_life) &&
        g_reflex_userid==ro_userid && g_player_life[g_reflex]==ro_life && !g_frozen;
}

bool:recovery_probe_route(const Float:origin[3],Float:now)
{
    if(!ro_started) return false;
    g_move_speed[g_reflex]=0.0;g_look_fixed[g_reflex]=false;
    if(!ro_phase || ro_trial>=sizeof ro_arms || !recovery_probe_identity()) return true;
    actor_reason(g_reflex,"objective","recovery_probe");
    if(ro_braking) return true;
    move_reflex_toward(g_reflex,origin,ro_goal,now);
    return true;
}

recovery_probe_adjust(const Float:origin[3],Float:time,&Float:speed,&Float:heading)
{
    if(!ro_braking || !recovery_probe_identity()) return;
    new Float:velocity[3];
    pev(g_reflex,pev_velocity,velocity);
    new Float:planar=floatsqroot(velocity[0]*velocity[0]+velocity[1]*velocity[1]);
    if(planar>35.0 && time-ro_blocked<0.24){
        heading=floatatan2(-velocity[1],-velocity[0],degrees);
        speed=floatmin(planar,175.0);
        return;
    }
    ro_braking=false;
    new trace=create_tr2(), bool:clear=nav_walk(origin,ro_nodes[1],trace);
    free_tr2(trace);
    log_message("RC_RF_READY %s %d %d %d %d %.3f %.3f %d",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,time-ro_blocked,planar,_:clear);
    // Consume exactly the original blocked waypoint in B. Never add an edge.
    if(planar<=35.0 && time-ro_blocked<=0.24 && clear && g_actor_route[g_reflex][route_cursor]==2 &&
        g_actor_path[g_reflex][1]==0 && g_actor_path[g_reflex][0]==1 && !nav_at(origin,ro_nodes[1],26.0) &&
        nav_plane_distance(origin,ro_nodes[1])>=2.0){
        g_actor_route[g_reflex][route_cursor]--;
        g_actor_route[g_reflex][route_watch]=false;
        g_actor_route[g_reflex][route_progress]=time;
        g_actor_route[g_reflex][route_retry]=time+0.65;
        move_reflex_toward(g_reflex,origin,ro_goal,time);
        speed=g_move_speed[g_reflex];heading=g_move_yaw[g_reflex];
    }else{
        speed=0.0;
        recovery_probe_end(0,clear ? "brake_deadline" : "brake_leg_unwalkable");
    }
}

recovery_probe_motor(const Float:origin[3],Float:speed,Float:heading)
{
    if(speed<=0.0 || !recovery_probe_identity() || !g_actor_route[g_reflex][route_cursor]) return;
    if(ro_phase==1 && !ro_initial_motor && g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1]==0){
        ro_initial_motor=true;
        log_message("RC_ROD_INITIAL %s %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,origin[0],origin[1],origin[2]);
    }
    if(ro_phase!=2 || ro_motor || ro_braking) return;
    new node=g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1];
    if(node<1 || node>2) return;
    new Float:expected=floatatan2(ro_nodes[node][1]-origin[1],ro_nodes[node][0]-origin[0],degrees);
    if(floatabs(angle_delta(heading,expected))>3.0) return;
    ro_choice=node;ro_motor=true;
    log_message("RC_RO_MOTOR %s %d %d %d %d %d %.3f %.3f %.3f",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,node,origin[0],origin[1],origin[2]);
}

recovery_probe_before(const Float:origin[3],Float:advance,Float:side,Float:now)
{
    ro_sample=false;
    if(ro_phase!=2 || !recovery_probe_identity() || ro_motor_samples>=24 || now<ro_sample_after) return;
    new Float:velocity[3], trace=create_tr2(), node=g_actor_route[g_reflex][route_cursor] ? g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1] : -1;
    new bool:clear=false;
    if(node>=1 && node<=2) clear=nav_walk(origin,ro_nodes[node],trace);
    free_tr2(trace);
    pev(g_reflex,pev_velocity,velocity);
    ro_sample=true;ro_motor_samples++;ro_sample_after=now+0.075;
    log_message("RC_RF_PRE %s %d %d %d %d %d %d %d %.3f %.3f %.3f %.3f %.3f %.3f %d",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ro_motor_samples,node,_:ro_braking,
        origin[0],origin[1],velocity[0],velocity[1],advance,side,_:clear);
}

recovery_probe_after()
{
    if(!ro_sample || !recovery_probe_identity()) return;
    new Float:origin[3],Float:velocity[3];
    pev(g_reflex,pev_origin,origin);pev(g_reflex,pev_velocity,velocity);
    log_message("RC_RF_POST %s %d %d %d %d %d %.3f %.3f %.3f %.3f",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ro_motor_samples,
        origin[0],origin[1],velocity[0],velocity[1]);
    ro_sample=false;
}

recovery_probe_remove()
{
    if(ro_entity>0 && pev_valid(ro_entity) && pev_serial(ro_entity)==ro_entity_serial)
        engfunc(EngFunc_RemoveEntity,ro_entity);
    ro_entity=0;
}

bool:recovery_probe_wall(movement)
{
    ro_entity=engfunc(EngFunc_CreateNamedEntity,engfunc(EngFunc_AllocString,"info_target"));
    if(ro_entity<=0 || !pev_valid(ro_entity)) return false;
    ro_entity_serial=pev_serial(ro_entity);
    new const Float:mins[3]={-6.0,-12.0,-36.0},Float:maxs[3]={6.0,12.0,48.0};
    set_pev(ro_entity,pev_solid,SOLID_BBOX);
    set_pev(ro_entity,pev_movetype,movement);
    engfunc(EngFunc_SetSize,ro_entity,mins,maxs);
    engfunc(EngFunc_SetOrigin,ro_entity,ro_wall);
    return pev(ro_entity,pev_solid)==SOLID_BBOX && pev(ro_entity,pev_movetype)==movement;
}

bool:recovery_probe_trace(const stage[],const Float:from[3],const Float:to[3],trace,bool:blocked)
{
    if(ro_entity && (!pev_valid(ro_entity) || pev_serial(ro_entity)!=ro_entity_serial)) return false;
    // Capture the direct hull witness before nav_walk reuses the trace handle.
    engfunc(EngFunc_TraceHull,from,to,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    new Float:fraction;
    get_tr2(trace,TR_flFraction,fraction);
    new hit=get_tr2(trace,TR_pHit),start_solid=get_tr2(trace,TR_StartSolid);
    new bool:walk=nav_walk(from,to,trace);
    log_message("RC_ROD_TRACE %s %d %d %d %d %s %d %d %d %.6f %d %d %d",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,stage,ro_entity,
        ro_entity ? pev(ro_entity,pev_solid) : 0,ro_entity ? pev(ro_entity,pev_movetype) : 0,
        fraction,hit,start_solid,_:walk);
    if(blocked) return !walk && ro_entity>0 && hit==ro_entity && fraction<0.985;
    return walk;
}

bool:recovery_probe_validate(const Float:at[3],trace)
{
    if(!recovery_probe_trace("absent",at,ro_nodes[0],trace,false)) return false;
    // A negative control measures the previous fixture's collision mode.
    if(!recovery_probe_wall(MOVETYPE_NONE)) return false;
    recovery_probe_trace("legacy_box",at,ro_nodes[0],trace,false);
    recovery_probe_remove();
    if(!recovery_probe_wall(MOVETYPE_PUSHSTEP)) return false;
    new bool:blocked=recovery_probe_trace("present",at,ro_nodes[0],trace,true);
    new bool:direct=recovery_probe_trace("direct",at,ro_goal,trace,true);
    new bool:left=recovery_probe_trace("left",at,ro_nodes[1],trace,false);
    new bool:right=recovery_probe_trace("right",at,ro_nodes[2],trace,false);
    recovery_probe_remove();
    new bool:restored=recovery_probe_trace("removed",at,ro_nodes[0],trace,false);
    log_message("RC_ROD_GATE %s %d %d %d %d %d %d %d %d %d",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,_:blocked,_:direct,_:left,_:right,_:restored);
    return blocked && direct && left && right && restored;
}

recovery_probe_end(outcome,const reason[])
{
    recovery_probe_remove();
    log_message("RC_ROD_TERMINAL %s %d %d %d %d %s",g_lr_session,ro_trial+1,
        ro_round,ro_life,ro_userid,reason);
    log_message("RC_RO_END %s %d %d %d %d %d",g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,outcome);
    if(!ro_diagnostic){
        log_message("RC_ROD_REFUSED %s %s",g_lr_session,reason);
        ro_phase=0;g_move_speed[g_reflex]=0.0;remove_task(13521);
        return;
    }
    if(++ro_trial>=sizeof ro_arms){
        ro_phase=0;g_move_speed[g_reflex]=0.0;
        log_message("RC_RO_COMPLETE %s %d",g_lr_session,ro_trial);
        remove_task(13521);
    }else if(owned_reflex() && g_reflex_userid==ro_userid && g_reflex_serial==ro_serial) recovery_probe_round();
    else remove_task(13521);
}

public recovery_probe_observe()
{
    new Float:now=get_gametime(),Float:at[3];
    if(!owned_reflex() || g_reflex_serial!=ro_serial || g_reflex_userid!=ro_userid){
        recovery_probe_remove();remove_task(13521);
        log_message("RC_ROD_REFUSED %s actor_identity_changed",g_lr_session);
        return;
    }
    if(!ro_phase){
        if(!g_frozen && now-ro_opened>=2.4 && is_user_alive(g_reflex)){
            ro_round=g_round;ro_life=g_player_life[g_reflex];
            if(!recovery_probe_identity()){recovery_probe_end(2,"actor_identity_changed");return;}
            log_message("RC_RO_OPEN %s %d %d %d %d %d",g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ro_arms[ro_trial]);
            engfunc(EngFunc_SetOrigin,g_reflex,ro_start);
            engfunc(EngFunc_DropToFloor,g_reflex);
            pev(g_reflex,pev_origin,at);
            log_message("RC_ROD_PLACED %s %d %d %d %d %.3f %.3f %.3f",
                g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,at[0],at[1],at[2]);
            if(!nav_at(at,ro_start,2.0)){recovery_probe_end(0,"initial_placement");return;}
            new trace=create_tr2();
            g_nav_count=3;
            for(new i=0;i<3;i++){
                copy_point(g_nav_node[i],ro_nodes[i]);
                for(new j=0;j<3;j++) g_nav_links[i][j]=false;
            }
            new bool:suffix=nav_walk(ro_nodes[0],ro_nodes[1],trace);
            new bool:leftGoal=nav_walk(ro_nodes[1],ro_goal,trace);
            new bool:rightGoal=nav_walk(ro_nodes[2],ro_goal,trace);
            log_message("RC_ROD_SUFFIX %s %d %d %d %d %d %d %d",g_lr_session,ro_trial+1,
                ro_round,ro_life,ro_userid,_:suffix,_:leftGoal,_:rightGoal);
            if(!ro_diagnostic){
                ro_diagnostic=recovery_probe_validate(at,trace);
                if(!ro_diagnostic || !suffix || !leftGoal || !rightGoal){
                    free_tr2(trace);
                    log_message("RC_ROD_REFUSED %s diagnostic_gate",g_lr_session);
                    recovery_probe_remove();
                    remove_task(13521);
                    return;
                }
                log_message("RC_ROD_ADMITTED %s",g_lr_session);
            }
            free_tr2(trace);
            if(!suffix || !leftGoal || !rightGoal){recovery_probe_end(0,"retained_suffix_unwalkable");return;}
            nav_reset(g_reflex,ro_userid,ro_life);
            g_actor_route[g_reflex][route_active]=true;
            copy_point(g_actor_route[g_reflex][route_destination],ro_goal);
            g_actor_path[g_reflex][1]=0;g_actor_path[g_reflex][0]=1;g_actor_route[g_reflex][route_cursor]=g_actor_route[g_reflex][route_count]=2;
            ro_phase=1;ro_opened=now;
        }else if(now-ro_opened>7.0){
            if(!ro_diagnostic){log_message("RC_ROD_REFUSED %s actor_not_ready",g_lr_session);remove_task(13521);}
            else recovery_probe_end(0,"actor_not_ready");
        }
        return;
    }
    if(!recovery_probe_identity()){recovery_probe_end(2,"actor_identity_changed");return;}
    if(g_actor_contact[g_reflex][contact_target]){recovery_probe_end(2,"contact_interrupt");return;}
    pev(g_reflex,pev_origin,at);
    if(ro_phase==1){
        if(!g_actor_route[g_reflex][route_cursor] || g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1]!=0){recovery_probe_end(0,"original_path_changed");return;}
        new Float:advance=at[0]-ro_start[0];
        if(now-ro_opened>1.8){
            recovery_probe_end(0,ro_initial_motor ? "initial_progress_timeout" : "initial_dispatch_missing");return;
        }
        if(advance<12.0) return;
        log_message("RC_ROD_PROGRESS %s %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,at[0],at[1],at[2]);
        if(advance>38.0 || floatabs(at[1]-ro_start[1])>6.0){recovery_probe_end(0,"outside_obstruction_envelope");return;}
        if(!ro_initial_motor){recovery_probe_end(0,"initial_dispatch_missing");return;}
        if(!recovery_probe_wall(MOVETYPE_PUSHSTEP)){recovery_probe_end(0,"obstacle_entity_or_state");return;}
        new trace=create_tr2();
        new bool:original=recovery_probe_trace("trial_original",at,ro_nodes[0],trace,true);
        new bool:direct=recovery_probe_trace("trial_direct",at,ro_goal,trace,true);
        new bool:left=recovery_probe_trace("trial_left",at,ro_nodes[1],trace,false);
        new bool:right=recovery_probe_trace("trial_right",at,ro_nodes[2],trace,false);
        free_tr2(trace);
        if(!original){recovery_probe_end(0,"original_not_blocked_by_obstacle");return;}
        if(!direct){recovery_probe_end(0,"direct_not_blocked_by_obstacle");return;}
        if(!left || !right){recovery_probe_end(0,left ? "right_unwalkable" : "left_unwalkable");return;}
        log_message("RC_RO_BLOCK %s %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,at[0],at[1],at[2]);
        ro_phase=2;ro_blocked=now;
        ro_braking=ro_arms[ro_trial]==1;
        if(ro_braking){
            g_move_speed[g_reflex]=0.0;
            log_message("RC_RF_BRAKE %s %d %d %d %d",g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid);
        }
        return;
    }
    new ms=floatround((now-ro_blocked)*1000.0);
    if(ro_motor){
        log_message("RC_RO_POSE %s %d %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ms,at[0],at[1],at[2]);
        if(nav_at(at,ro_nodes[ro_choice],26.0)){recovery_probe_end(ms<=2200 ? 1 : 3,ms<=2200 ? "arrival" : "late_arrival");return;}
        if(!g_actor_route[g_reflex][route_cursor] || g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1]!=ro_choice){
            log_message("RC_RF_CHANGE %s %d %d %d %d %d %d %d",
                g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ro_choice,
                g_actor_route[g_reflex][route_cursor] ? g_actor_path[g_reflex][g_actor_route[g_reflex][route_cursor]-1] : -1,g_actor_route[g_reflex][route_result]);
            recovery_probe_end(2,"recovery_target_changed");return;
        }
    }
    if(ms>=2200) recovery_probe_end(ro_motor ? 3 : 0,ro_motor ? "recovery_progress_timeout" : "recovery_dispatch_missing");
}
