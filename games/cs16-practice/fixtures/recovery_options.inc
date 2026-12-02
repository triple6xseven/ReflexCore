// Development-only hooks. The native motor executes both arms.
new g_rd_trial, g_rd_arm, g_rd_stage, g_rd_round, g_rd_life, g_rd_userid, g_rd_recoveries;
new g_rd_suffix[NAV_LIMIT], g_rd_suffix_count, g_rd_last;
new Float:g_rd_origin[3], Float:g_rd_target[3], Float:g_rd_goal[3], Float:g_rd_at;
new bool:g_rd_dispatched;

recovery_prepare(const Float:origin[3],Float:now,trace)
{
    g_rd_suffix_count=0;
    if(g_rd_stage==2){
        g_rd_stage=3;
        return;
    }
    if(g_rd_stage!=1 || g_nav_cursor<2 || !equal(g_goal,"objective") ||
        !equal(g_reason,"approach_site")) return;
    // The trigger is an unsupported current segment or a sustained stall,
    // with an existing route suffix to preserve. Initial planning is excluded.
    new blocked=g_nav_path[g_nav_cursor-1], next=g_nav_path[g_nav_cursor-2];
    if(now-g_nav_progress<=1.35 && nav_walk(origin,g_nav_node[blocked],trace)) return;
    g_rd_recoveries++;
    if(nav_plane_distance(origin,g_nav_node[next])<=32.0 || nav_at(origin,g_nav_node[next],32.0) ||
        !nav_walk(origin,g_nav_node[next],trace)) return;
    g_rd_last=g_nav_last_node;
    g_rd_suffix_count=g_nav_cursor-1;
    for(new i=0;i<g_rd_suffix_count;i++) g_rd_suffix[i]=g_nav_path[i];
}

recovery_route(const Float:origin[3],const Float:goal[3],Float:now,bool:planned)
{
    if(!g_rd_suffix_count || !planned || g_rd_stage!=1 || g_frozen) return;
    new base=g_nav_path[g_nav_cursor-1], repair=g_rd_suffix[g_rd_suffix_count-1];
    if(base==repair || nav_plane_distance(origin,g_nav_node[base])<=32.0) return;
    new Float:base_distance=nav_plane_distance(origin,g_nav_node[base]);
    new Float:repair_distance=nav_plane_distance(origin,g_nav_node[repair]);
    new Float:cosine=((g_nav_node[base][0]-origin[0])*(g_nav_node[repair][0]-origin[0])+
        (g_nav_node[base][1]-origin[1])*(g_nav_node[repair][1]-origin[1]))/(base_distance*repair_distance);
    // Difference in the actual first legs, regardless of attached vertex IDs.
    new angle=floatround(floatacos(floatclamp(cosine,-1.0,1.0),degrees));
    if(angle<35 || nav_plane_distance(g_nav_node[base],g_nav_node[repair])<64.0) return;

    new chosen=g_rd_arm ? repair : base;
    if(g_rd_arm){
        for(new i=0;i<g_rd_suffix_count;i++) g_nav_path[i]=g_rd_suffix[i];
        g_nav_last_node=g_rd_last;
        g_nav_cursor=g_nav_count_path=g_rd_suffix_count;
    }
    g_rd_stage=2;
    g_rd_at=now;
    g_rd_dispatched=false;
    copy_point(g_rd_origin,origin);
    copy_point(g_rd_target,g_nav_node[chosen]);
    copy_point(g_rd_goal,goal);
    log_message("RC_RD_CHOICE %s %d %d %d %d %d %d %d %.3f %.3f %.3f %.3f %.3f %.3f %.3f %.3f %.3f",
        g_lr_session,g_rd_trial,g_rd_round,g_rd_life,g_rd_userid,base+1,repair+1,chosen+1,
        origin[0],origin[1],origin[2],g_nav_node[base][0],g_nav_node[base][1],g_nav_node[base][2],
        g_nav_node[repair][0],g_nav_node[repair][1],g_nav_node[repair][2]);
}

recovery_motor(const Float:origin[3],Float:speed)
{
    if(g_rd_stage!=2 || g_rd_dispatched || speed<=0.0 ||
        g_round!=g_rd_round || g_player_life[g_reflex]!=g_rd_life ||
        g_reflex_userid!=g_rd_userid || !equal(g_goal,"objective") || g_contact ||
        !g_nav_cursor || get_distance_f(g_nav_dest,g_rd_goal)>35.0 ||
        get_distance_f(g_nav_node[g_nav_path[g_nav_cursor-1]],g_rd_target)>1.0) return;
    g_rd_dispatched=true;
    log_message("RC_RD_MOTOR %s %d %d %d %d %.3f %.3f %.3f",
        g_lr_session,g_rd_trial,g_rd_round,g_rd_life,g_rd_userid,origin[0],origin[1],origin[2]);
}
