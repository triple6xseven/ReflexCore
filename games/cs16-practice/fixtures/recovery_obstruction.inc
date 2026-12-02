// Staged only in the owned probe. The production motor executes both arms.
new const ro_arms[]={0,1,1,0};
new const Float:ro_start[3]={-832.0,-800.0,164.1};
new const Float:ro_nodes[3][3]={{-682.0,-800.0,164.1},{-722.0,-690.0,164.1},{-722.0,-910.0,167.45}};
new const Float:ro_goal[3]={-572.0,-845.0,164.1},Float:ro_wall[3]={-752.0,-800.0,164.1};
new ro_trial,ro_phase,ro_entity,ro_round,ro_life,ro_userid,ro_choice;
new Float:ro_opened,Float:ro_blocked;
new bool:ro_motor,bool:ro_started;

recovery_probe_round()
{
    g_hold=true;ro_phase=0;ro_choice=-1;ro_motor=false;
    ro_round=ro_life=ro_userid=0;
    ro_opened=get_gametime();
    server_cmd("sv_restart 1");
}

public recovery_obstruction()
{
    if(ro_started || !lobby_is_local() || get_playersnum()!=0 ||
        !learning_hash(g_lr_session,32) || !join_reflex(_:CS_TEAM_T,0)) return PLUGIN_HANDLED;
    ro_started=true;
    server_cmd("yb add 2 0 2 1 Practice-CT");
    set_cvar_num("yb_stop_bots",1);
    recovery_probe_round();
    set_task(0.10,"recovery_probe_observe",13521,"",0,"b");
    return PLUGIN_HANDLED;
}

bool:recovery_probe_identity()
{
    return owned_reflex() && is_user_alive(g_reflex) && g_round==ro_round &&
        g_reflex_userid==ro_userid && g_player_life[g_reflex]==ro_life && !g_frozen;
}

bool:recovery_probe_allow_repair()
{
    return !ro_started || ro_trial>=sizeof ro_arms || ro_arms[ro_trial]==1;
}

bool:recovery_probe_route(const Float:origin[3],Float:now)
{
    if(!ro_started) return false;
    g_move_speed=0.0;g_look_fixed=false;
    if(!ro_phase || ro_trial>=sizeof ro_arms || !recovery_probe_identity()) return true;
    actor_reason("objective","recovery_probe");
    nav_motion(origin,ro_goal,now,g_move_yaw,g_move_speed);
    return true;
}

recovery_probe_motor(const Float:origin[3],Float:speed,Float:heading)
{
    if(ro_phase!=2 || ro_motor || speed<=0.0 || !recovery_probe_identity() || !g_nav_cursor) return;
    new node=g_nav_path[g_nav_cursor-1];
    if(node<1 || node>2) return;
    new Float:expected=floatatan2(ro_nodes[node][1]-origin[1],ro_nodes[node][0]-origin[0],degrees);
    if(floatabs(angle_delta(heading,expected))>3.0) return;
    ro_choice=node;ro_motor=true;
    log_message("RC_RO_MOTOR %s %d %d %d %d %d %.3f %.3f %.3f",
        g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,node,origin[0],origin[1],origin[2]);
}

recovery_probe_end(outcome)
{
    if(pev_valid(ro_entity)) engfunc(EngFunc_RemoveEntity,ro_entity);
    ro_entity=0;
    log_message("RC_RO_END %s %d %d %d %d %d",g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,outcome);
    if(++ro_trial>=sizeof ro_arms){
        ro_phase=0;g_move_speed=0.0;
        log_message("RC_RO_COMPLETE %s %d",g_lr_session,ro_trial);
        remove_task(13521);
    }else recovery_probe_round();
}

public recovery_probe_observe()
{
    new Float:now=get_gametime(),Float:at[3];
    if(!ro_phase){
        if(!g_frozen && now-ro_opened>=2.4 && owned_reflex() && is_user_alive(g_reflex)){
            ro_round=g_round;ro_life=g_player_life[g_reflex];ro_userid=g_reflex_userid;
            log_message("RC_RO_OPEN %s %d %d %d %d %d",g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ro_arms[ro_trial]);
            engfunc(EngFunc_SetOrigin,g_reflex,ro_start);
            engfunc(EngFunc_DropToFloor,g_reflex);
            pev(g_reflex,pev_origin,at);
            new trace=create_tr2(),bool:valid=nav_at(at,ro_start,2.0);
            g_nav_count=3;
            for(new i=0;i<3;i++){
                copy_point(g_nav_node[i],ro_nodes[i]);
                for(new j=0;j<3;j++) g_nav_links[i][j]=false;
                valid=valid && nav_walk(at,ro_nodes[i],trace);
            }
            valid=valid && nav_walk(ro_nodes[0],ro_nodes[1],trace) &&
                nav_walk(ro_nodes[1],ro_goal,trace) && nav_walk(ro_nodes[2],ro_goal,trace);
            free_tr2(trace);
            if(!valid){recovery_probe_end(0);return;}
            nav_reset();g_nav_active=true;copy_point(g_nav_dest,ro_goal);
            g_nav_path[1]=0;g_nav_path[0]=1;g_nav_cursor=g_nav_count_path=2;
            ro_phase=1;ro_opened=now;
        }else if(now-ro_opened>7.0) recovery_probe_end(0);
        return;
    }
    if(!recovery_probe_identity() || g_contact){recovery_probe_end(2);return;}
    pev(g_reflex,pev_origin,at);
    if(ro_phase==1){
        if(now-ro_opened>1.8){recovery_probe_end(0);return;}
        new Float:advance=at[0]-ro_start[0];
        if(advance<12.0) return;
        if(advance>38.0 || floatabs(at[1]-ro_start[1])>6.0 || !g_nav_cursor ||
            g_nav_path[g_nav_cursor-1]!=0){recovery_probe_end(0);return;}
        ro_entity=engfunc(EngFunc_CreateNamedEntity,engfunc(EngFunc_AllocString,"info_target"));
        if(!pev_valid(ro_entity)){recovery_probe_end(0);return;}
        new const Float:mins[3]={-6.0,-12.0,-36.0},Float:maxs[3]={6.0,12.0,40.0};
        set_pev(ro_entity,pev_solid,SOLID_BBOX);set_pev(ro_entity,pev_movetype,MOVETYPE_NONE);
        engfunc(EngFunc_SetSize,ro_entity,mins,maxs);engfunc(EngFunc_SetOrigin,ro_entity,ro_wall);
        new trace=create_tr2();
        new bool:valid=!nav_walk(at,ro_nodes[0],trace) && !nav_walk(at,ro_goal,trace)
            && nav_walk(at,ro_nodes[1],trace) && nav_walk(at,ro_nodes[2],trace);
        free_tr2(trace);
        if(!valid){recovery_probe_end(0);return;}
        log_message("RC_RO_BLOCK %s %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,at[0],at[1],at[2]);
        ro_phase=2;ro_blocked=now;
        return;
    }
    new ms=floatround((now-ro_blocked)*1000.0);
    if(ro_motor){
        log_message("RC_RO_POSE %s %d %d %d %d %d %.3f %.3f %.3f",
            g_lr_session,ro_trial+1,ro_round,ro_life,ro_userid,ms,at[0],at[1],at[2]);
        if(nav_at(at,ro_nodes[ro_choice],26.0)){recovery_probe_end(1);return;}
        if(!g_nav_cursor || g_nav_path[g_nav_cursor-1]!=ro_choice){recovery_probe_end(2);return;}
    }
    if(ms>=2200) recovery_probe_end(ro_motor ? 3 : 0);
}
