// Dust II corridor graph from the two BSP-validated routes, with live attachment
// and hull-checked links. Nodes describe traversal geometry, not bomb identity.
#define NAV_LIMIT 256
#define NAV_NONE -1

new Float:g_nav_node[NAV_LIMIT][3], g_nav_count, g_nav_site[2];
new bool:g_nav_links[NAV_LIMIT][NAV_LIMIT];
enum { nav_unavailable, nav_moving, nav_arrived, nav_retrying };
enum ActorPhase { actor_perception, actor_tactics, actor_phase_count };
enum ActorRoute {
    route_userid, route_life,
    route_count, route_cursor, route_last_node,
    route_block_from, route_block_to, Float:route_block_until,
    Float:route_retry, Float:route_progress,
    Float:route_destination[3], Float:route_target[3], Float:route_best, Float:route_last_tick,
    bool:route_watch, bool:route_active, bool:route_direct, route_result,
    route_site, Float:route_site_since, Float:route_site_sample, Float:route_site_origin[3],
    route_objective_site, route_objective_failed[2], route_objective_failures,
    Float:route_objective_retry, bool:route_objective_approaching,
    Float:route_motor_at, Float:route_phase_at[actor_phase_count]
};
new g_actor_route[PLAYER_LIMIT+1][ActorRoute];
new g_actor_path[PLAYER_LIMIT+1][NAV_LIMIT];

copy_point(Float:dest[3],const Float:source[3])
{
    for(new i=0;i<3;i++) dest[i]=source[i];
}

bool:nav_hull(const Float:from[3],const Float:to[3],trace,actor=0)
{
    engfunc(EngFunc_TraceHull,from,to,IGNORE_MONSTERS,HULL_HUMAN,actor ? actor : g_reflex,trace);
    new Float:fraction;
    get_tr2(trace,TR_flFraction,fraction);
    return fraction>=0.985 && !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid);
}

Float:nav_plane_distance(const Float:a[3], const Float:b[3])
{
    new Float:x=a[0]-b[0], Float:y=a[1]-b[1];
    return floatsqroot(x*x+y*y);
}

bool:nav_at(const Float:from[3],const Float:target[3],Float:radius)
{
    return nav_plane_distance(from,target)<=radius && floatabs(from[2]-target[2])<=24.0;
}

bool:nav_straight(const Float:from[3],const Float:to[3],trace,actor)
{
    new Float:distance=get_distance_f(from,to);
    if(distance>352.0 || floatabs(from[2]-to[2])>72.0) return false;
    if(!nav_hull(from,to,trace,actor)){
        new Float:a[3], Float:b[3];
        copy_point(a,from);copy_point(b,to);
        a[2]+=18.0;b[2]+=18.0;
        if(!nav_hull(from,a,trace,actor) || !nav_hull(a,b,trace,actor)) return false;
    }
    new Float:sample[3], Float:drop[3], Float:fraction, steps=max(1,floatround(distance/64.0,floatround_ceil));
    for(new i=1;i<=steps;i++){
        for(new k=0;k<3;k++) sample[k]=from[k]+(to[k]-from[k])*float(i)/float(steps);
        sample[2]+=18.0;
        copy_point(drop,sample);drop[2]-=52.0;
        engfunc(EngFunc_TraceHull,sample,drop,IGNORE_MONSTERS,HULL_HUMAN,actor,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || fraction>=1.0) return false;
    }
    return true;
}

bool:nav_walk(const Float:from[3],const Float:to[3],trace,actor=0)
{
    if(!actor) actor=g_reflex;
    new Float:distance=nav_plane_distance(from,to);
    if(distance>352.0 || floatabs(from[2]-to[2])>100.0) return false;
    if(nav_straight(from,to,trace,actor)) return true;
    new steps=max(1,floatround(distance/20.0,floatround_ceil));
    new Float:prior[3], Float:sample[3], Float:drop[3], Float:raised[3], Float:fraction;
    copy_point(prior,from);
    for(new i=1;i<=steps;i++){
        for(new k=0;k<2;k++) sample[k]=from[k]+(to[k]-from[k])*float(i)/float(steps);
        sample[2]=prior[2]+18.0;
        copy_point(drop,sample);drop[2]-=52.0;
        engfunc(EngFunc_TraceHull,sample,drop,IGNORE_MONSTERS,HULL_HUMAN,actor,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid) || fraction>=1.0) return false;
        get_tr2(trace,TR_vecEndPos,sample);
        sample[2]+=0.5;
        if(!nav_hull(prior,sample,trace,actor)){
            copy_point(raised,prior);raised[2]+=18.0;
            if(!nav_hull(prior,raised,trace,actor)) return false;
            drop[0]=sample[0];drop[1]=sample[1];drop[2]=raised[2];
            if(!nav_hull(raised,drop,trace,actor) || !nav_hull(drop,sample,trace,actor)) return false;
        }
        copy_point(prior,sample);
    }
    return floatabs(prior[2]-to[2])<=28.0;
}

nav_add(const Float:point[3])
{
    for(new n=0;n<g_nav_count;n++) if(get_distance_f(point,g_nav_node[n])<=12.0) return n;
    if(g_nav_count>=NAV_LIMIT) return NAV_NONE;
    copy_point(g_nav_node[g_nav_count],point);
    return g_nav_count++;
}

load_navigation(const routeRoot[]="addons/reflex-lobby")
{
    g_nav_site[0]=g_nav_site[1]=NAV_NONE;
    for(new corridor=0;corridor<4;corridor++){
        new path[124];
        formatex(path,charsmax(path),"%s/route%d.txt",routeRoot,corridor);
        new file=fopen(path,"rt");
        if(!file) continue;
        new line[96],x[24],y[24],z[24],node,prior=NAV_NONE,Float:point[3];
        while(fgets(file,line,charsmax(line))){
            if(parse(line,x,charsmax(x),y,charsmax(y),z,charsmax(z))!=3) break;
            point[0]=str_to_float(x);point[1]=str_to_float(y);point[2]=str_to_float(z);
            node=nav_add(point);
            if(node==NAV_NONE) break;
            if(prior!=NAV_NONE && node!=prior){
                g_nav_links[prior][node]=true;
                g_nav_links[node][prior]=true;
            }
            prior=node;
        }
        fclose(file);
        if(corridor<2) g_nav_site[corridor]=prior;
    }
    new trace=create_tr2();
    for(new a=0;a<g_nav_count;a++){
        for(new b=a+1;b<g_nav_count;b++){
            if(g_nav_links[a][b] || get_distance_f(g_nav_node[a],g_nav_node[b])>=120.0) continue;
            g_nav_links[a][b]=nav_walk(g_nav_node[a],g_nav_node[b],trace);
            g_nav_links[b][a]=nav_walk(g_nav_node[b],g_nav_node[a],trace);
        }
    }
    free_tr2(trace);
    server_print("Lobby navigation vertices=%d",g_nav_count);
}

bool:route_matches(actor,userid,life)
{
    return actor>0 && actor<=PLAYER_LIMIT && userid>0 && life>=0 &&
        g_actor_route[actor][route_userid]==userid && g_actor_route[actor][route_life]==life;
}

clear_route(actor)
{
    g_actor_route[actor][route_count]=g_actor_route[actor][route_cursor]=0;
    g_actor_route[actor][route_last_node]=g_actor_route[actor][route_block_from]=g_actor_route[actor][route_block_to]=NAV_NONE;
    g_actor_route[actor][route_retry]=g_actor_route[actor][route_progress]=g_actor_route[actor][route_block_until]=0.0;
    g_actor_route[actor][route_active]=g_actor_route[actor][route_direct]=g_actor_route[actor][route_watch]=false;
    g_actor_route[actor][route_result]=nav_unavailable;
}

bool:set_site_objective(actor,userid,life,site)
{
    if(!route_matches(actor,userid,life) || site<NAV_NONE || site>1) return false;
    g_actor_route[actor][route_objective_site]=site;
    return true;
}

reset_site_objective(actor,userid,life)
{
    if(!set_site_objective(actor,userid,life,NAV_NONE)) return;
    g_actor_route[actor][route_objective_failed][0]=g_actor_route[actor][route_objective_failed][1]=0;
    g_actor_route[actor][route_objective_failures]=0;
    g_actor_route[actor][route_objective_retry]=0.0;
    g_actor_route[actor][route_objective_approaching]=false;
}

bool:retry_site_objective(actor,userid,life,Float:now,bool:arrived)
{
    if(!route_matches(actor,userid,life)) return false;
    new site=g_actor_route[actor][route_objective_site];
    if(site==NAV_NONE) return false;
    new alternate=1-site;
    new bool:available=g_nav_site[alternate]>=0 && !g_actor_route[actor][route_objective_failed][alternate];
    if(arrived && !available) return false;
    g_actor_route[actor][route_objective_failed][site]=1;
    if(available) g_actor_route[actor][route_objective_site]=alternate;
    else g_actor_route[actor][route_objective_failed][0]=g_actor_route[actor][route_objective_failed][1]=0;
    g_actor_route[actor][route_objective_retry]=now+(arrived ? 0.75 : 1.25);
    g_actor_route[actor][route_objective_failures]=0;
    return true;
}

// Binding is reserved for the checked actor lifecycle. Action paths must match it.
bool:bind_actor_route(actor,userid,life)
{
    if(actor<=0 || actor>PLAYER_LIMIT || userid<=0 || life<0 ||
        (g_actor_route[actor][route_userid]==userid && life<g_actor_route[actor][route_life])) return false;
    g_actor_route[actor][route_userid]=userid;
    g_actor_route[actor][route_life]=life;
    clear_route(actor);
    g_actor_route[actor][route_motor_at]=0.0;
    refresh_actor_perception_and_tactics(actor,userid,life);
    g_actor_route[actor][route_site]=NAV_NONE;
    reset_site_objective(actor,userid,life);
    return true;
}

// Motor samples below the minimum interval accumulate without moving the clock.
bool:begin_actor_tick(actor,userid,life,Float:now,&Float:interval)
{
    if(!route_matches(actor,userid,life)) return false;
    new Float:previous=g_actor_route[actor][route_motor_at];
    if(previous==0.0 || now<previous){
        g_actor_route[actor][route_motor_at]=now;
        return false;
    }
    interval=now-previous;
    if(interval<0.010) return false;
    g_actor_route[actor][route_motor_at]=now;
    return true;
}

bool:actor_phase_due(actor,userid,life,ActorPhase:phase,Float:now)
{
    return route_matches(actor,userid,life) && now>=g_actor_route[actor][route_phase_at][phase];
}

set_actor_phase_deadline(actor,userid,life,ActorPhase:phase,Float:deadline)
{
    if(route_matches(actor,userid,life)) g_actor_route[actor][route_phase_at][phase]=deadline;
}

refresh_actor_perception_and_tactics(actor,userid,life)
{
    set_actor_phase_deadline(actor,userid,life,actor_perception,0.0);
    set_actor_phase_deadline(actor,userid,life,actor_tactics,0.0);
}

retire_actor_route(actor,userid,life)
{
    if(route_matches(actor,userid,life)) g_actor_route[actor][route_userid]=0;
}

nav_reset(actor,userid,life)
{
    if(route_matches(actor,userid,life)) clear_route(actor);
}

nav_result(actor,userid,life)
{
    return route_matches(actor,userid,life) ? g_actor_route[actor][route_result] : nav_unavailable;
}

reset_site_watch(actor,userid,life)
{
    if(route_matches(actor,userid,life)) g_actor_route[actor][route_site]=NAV_NONE;
}

// Measure across replans only while the same site owns movement.
bool:site_motion_stalled(actor,userid,life,site,const Float:origin[3],Float:now)
{
    if(!route_matches(actor,userid,life)) return false;
    if(g_actor_route[actor][route_site]!=site || now-g_actor_route[actor][route_site_sample]>0.35 ||
        nav_plane_distance(g_actor_route[actor][route_site_origin],origin)>=24.0){
        g_actor_route[actor][route_site]=site;
        g_actor_route[actor][route_site_since]=now;
        copy_point(g_actor_route[actor][route_site_origin],origin);
    }
    g_actor_route[actor][route_site_sample]=now;
    return now-g_actor_route[actor][route_site_since]>=4.0;
}

nav_goal_costs(const Float:goal[3],trace,Float:cost[NAV_LIMIT],parents[NAV_LIMIT],actor,blocked_from,blocked_to)
{
    static bool:visited[NAV_LIMIT];
    for(new n=0;n<g_nav_count;n++){
        visited[n]=false;
        parents[n]=NAV_NONE;
        cost[n]=nav_walk(g_nav_node[n],goal,trace,actor) ? get_distance_f(g_nav_node[n],goal) : 999999.0;
    }
    for(new i=0;i<g_nav_count;i++){
        new best=NAV_NONE, Float:bestCost=999999.0;
        for(new n=0;n<g_nav_count;n++){
            if(!visited[n] && cost[n]<bestCost){best=n;bestCost=cost[n];}
        }
        if(best==NAV_NONE) break;
        visited[best]=true;
        for(new n=0;n<g_nav_count;n++){
            if(visited[n] || !g_nav_links[n][best]) continue;
            if(n==blocked_from && best==blocked_to) continue;
            new Float:link=bestCost+get_distance_f(g_nav_node[best],g_nav_node[n]);
            if(link<cost[n]){cost[n]=link;parents[n]=best;}
        }
    }
}

bool:nav_plan(actor,const Float:from[3],const Float:goal[3],Float:now,trace,zone_goal,bool:learning_owner)
{
    static Float:cost[NAV_LIMIT], parents[NAV_LIMIT];
    g_actor_route[actor][route_count]=g_actor_route[actor][route_cursor]=0;
    g_actor_route[actor][route_last_node]=NAV_NONE;
    g_actor_route[actor][route_progress]=now;
    g_actor_route[actor][route_watch]=false;
    g_actor_route[actor][route_retry]=now+0.65;
    copy_point(g_actor_route[actor][route_destination],goal);
    // Price attachments by searching backwards from the goal.
    nav_goal_costs(goal,trace,cost,parents,actor,
        now<g_actor_route[actor][route_block_until] ? g_actor_route[actor][route_block_from] : NAV_NONE,g_actor_route[actor][route_block_to]);
    new primary=NAV_NONE,alternate=NAV_NONE;
    new Float:first=999999.0,Float:second=999999.0;
    for(new n=0;n<g_nav_count;n++){
        if(cost[n]>=999999.0 || (now<g_actor_route[actor][route_block_until] && g_actor_route[actor][route_block_from]==NAV_NONE && n==g_actor_route[actor][route_block_to]) ||
            nav_plane_distance(from,g_nav_node[n])<2.0 || !nav_walk(from,g_nav_node[n],trace,actor)) continue;
        new Float:score=cost[n]+get_distance_f(from,g_nav_node[n]);
        if(score<first){
            second=first;alternate=primary;
            first=score;primary=n;
        }else if(score<second){second=score;alternate=n;}
    }
    if(primary==NAV_NONE){
        if(learning_owner && !g_probe && zone_goal && learning_mode()!=LEARN_OFF) learning_count(lr_no_route);
        return false;
    }
    if(learning_owner && g_lr_in_flight && (!zone_goal || g_lr_primary!=primary+1 || g_lr_goal!=zone_goal ||
        get_distance_f(goal,g_episode_goal)>35.0)) finish_approach(lr_replanned,from,now);
    if(learning_owner && zone_goal){
        if(alternate!=NAV_NONE && get_distance_f(g_nav_node[primary],g_nav_node[alternate])<=30.0) alternate=NAV_NONE;
#if defined RC_V2_POLICY_FIXTURE || defined RC_V2_ACQUISITION
        new bool:use_alternate=false;
#if defined RC_V2_POLICY_FIXTURE
        new decision[V2Decision], previous_sequence=g_lr_seq;
        if(!g_lr_in_flight && alternate!=NAV_NONE && g_lr_eval_arm>=0)
            use_alternate=learning_v2_select(_:cs_get_user_team(actor),zone_goal,primary+1,
                alternate+1,floatround(first),floatround(second),decision);
#else
        use_alternate=g_lr_explore && !g_lr_in_flight && alternate!=NAV_NONE && second-first<=128.0;
        g_lr_explore=false;
#endif
        if(use_alternate){
            new saved=primary;
            new Float:cost_swap=first;
            primary=alternate;first=second;
            alternate=saved;second=cost_swap;
        }
#endif
        start_approach(from,goal,now,zone_goal,primary+1,alternate==NAV_NONE ? -1 : alternate+1,
            floatround(first),alternate==NAV_NONE ? -1 : floatround(second));
#if defined RC_V2_POLICY_FIXTURE
        if(decision[v2_bound]){
            if(g_lr_in_flight && g_lr_seq==previous_sequence+1 && approach_life_matches())
                learning_v2_record(decision);
            else primary=decision[v2_primary]-1;
        }
#endif
    }
    new destination=primary;
    while(destination!=NAV_NONE && g_actor_route[actor][route_count]<NAV_LIMIT){
        g_actor_path[actor][g_actor_route[actor][route_count]++]=destination;
        destination=parents[destination];
    }
    for(new i=0;i<g_actor_route[actor][route_count]/2;i++){
        new right=g_actor_route[actor][route_count]-1-i,swap=g_actor_path[actor][i];
        g_actor_path[actor][i]=g_actor_path[actor][right];g_actor_path[actor][right]=swap;
    }
    g_actor_route[actor][route_cursor]=g_actor_route[actor][route_count];
    return true;
}

#if defined RC_RECOVERY_DEVELOPMENT
#include "recovery_options.inc"
#endif

bool:nav_motion(actor,userid,life,const Float:origin[3],const Float:goal[3],Float:now,
    &Float:yaw,&Float:speed,Float:radius,zone_goal)
{
    speed=0.0;
    if(!route_matches(actor,userid,life)) return false;
    // Approach collection still belongs to the single existing learning actor.
    new bool:learning_owner=actor==g_reflex && userid==g_reflex_userid;
    if(nav_at(origin,goal,radius)){
        g_actor_route[actor][route_active]=g_actor_route[actor][route_direct]=g_actor_route[actor][route_watch]=false;
        g_actor_route[actor][route_cursor]=0;
        g_actor_route[actor][route_result]=nav_arrived;
        return true;
    }

    new bool:changed=!g_actor_route[actor][route_active] || get_distance_f(goal,g_actor_route[actor][route_destination])>72.0;
    if(changed){
        clear_route(actor);
        copy_point(g_actor_route[actor][route_destination],goal);
        g_actor_route[actor][route_active]=true;
        g_actor_route[actor][route_progress]=now;
    }
    // Movement sideways against a corner is not progress toward the issued leg.
    // Suspend the stall clock while contact or another intent owns movement.
    if(now-g_actor_route[actor][route_last_tick]>0.35) g_actor_route[actor][route_watch]=false;
    g_actor_route[actor][route_last_tick]=now;
    new Float:remaining=get_distance_f(origin,g_actor_route[actor][route_target]);
    if(!g_actor_route[actor][route_watch] || remaining+7.0<=g_actor_route[actor][route_best]){
        g_actor_route[actor][route_best]=remaining;
        g_actor_route[actor][route_progress]=now;
    }
    new trace=create_tr2(), Float:point[3];
    g_actor_route[actor][route_result]=nav_retrying;
    // Keep an active graph segment until its successor is physically reachable.
    while(g_actor_route[actor][route_cursor]){
        new node=g_actor_path[actor][g_actor_route[actor][route_cursor]-1];
        if(!nav_at(origin,g_nav_node[node],26.0)) break;
        if(g_actor_route[actor][route_cursor]>1){
            if(!nav_walk(origin,g_nav_node[g_actor_path[actor][g_actor_route[actor][route_cursor]-2]],trace,actor)) break;
        }else if(!nav_walk(origin,goal,trace,actor)) break;
        g_actor_route[actor][route_cursor]--;
        g_actor_route[actor][route_last_node]=node;
        g_actor_route[actor][route_progress]=now;
        g_actor_route[actor][route_watch]=false;
    }

    if(g_actor_route[actor][route_direct] || !g_actor_route[actor][route_cursor]){
        if(now-g_actor_route[actor][route_progress]<=1.35 && nav_plane_distance(origin,goal)>=2.0 && nav_walk(origin,goal,trace,actor)){
            if(learning_owner && !g_actor_route[actor][route_direct] && !g_probe && zone_goal &&
                !g_lr_in_flight && now>=g_episode_retry && get_distance_f(origin,goal)>=80.0)
                start_approach(origin,goal,now,zone_goal,0,-1,floatround(get_distance_f(origin,goal)),-1);
            g_actor_route[actor][route_direct]=true;
            copy_point(point,goal);
            g_actor_route[actor][route_result]=nav_moving;
        }else g_actor_route[actor][route_direct]=false;
    }
    if(g_actor_route[actor][route_result]!=nav_moving && g_actor_route[actor][route_cursor] && now-g_actor_route[actor][route_progress]<=1.35 &&
        nav_plane_distance(origin,g_nav_node[g_actor_path[actor][g_actor_route[actor][route_cursor]-1]])>=2.0 &&
        nav_walk(origin,g_nav_node[g_actor_path[actor][g_actor_route[actor][route_cursor]-1]],trace,actor)){
        copy_point(point,g_nav_node[g_actor_path[actor][g_actor_route[actor][route_cursor]-1]]);
        g_actor_route[actor][route_result]=nav_moving;
    }
    if(g_actor_route[actor][route_result]!=nav_moving && now>=g_actor_route[actor][route_retry]){
        if(g_actor_route[actor][route_cursor]){
            g_actor_route[actor][route_block_from]=g_actor_route[actor][route_last_node];
            g_actor_route[actor][route_block_to]=g_actor_path[actor][g_actor_route[actor][route_cursor]-1];
            g_actor_route[actor][route_block_until]=now+4.0;
        }
#if defined RC_RECOVERY_DEVELOPMENT
        if(learning_owner && recovery_bound(actor)) recovery_prepare(actor,origin,now,trace);
        new bool:planned=nav_plan(actor,origin,goal,now,trace,zone_goal,learning_owner);
        if(learning_owner && recovery_bound(actor)) recovery_route(actor,origin,goal,now,planned);
        if(planned){
#else
        if(nav_plan(actor,origin,goal,now,trace,zone_goal,learning_owner)){
#endif
            copy_point(point,g_nav_node[g_actor_path[actor][g_actor_route[actor][route_cursor]-1]]);
            g_actor_route[actor][route_result]=nav_moving;
        }else g_actor_route[actor][route_result]=nav_unavailable;
    }
    free_tr2(trace);
    if(g_actor_route[actor][route_result]!=nav_moving) return false;

    new Float:xy=nav_plane_distance(origin,point);
    if(xy<2.0) return false;
    if(!g_actor_route[actor][route_watch] || get_distance_f(point,g_actor_route[actor][route_target])>8.0){
        copy_point(g_actor_route[actor][route_target],point);
        g_actor_route[actor][route_best]=get_distance_f(origin,point);
        g_actor_route[actor][route_progress]=now;
        g_actor_route[actor][route_watch]=true;
    }
    yaw=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
    speed=floatclamp(xy*6.0,65.0,225.0);
    return true;
}
