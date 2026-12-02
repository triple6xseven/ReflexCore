// Dust II corridor graph from the two BSP-validated routes, with live attachment
// and hull-checked links. Nodes describe traversal geometry, not bomb identity.
#define NAV_LIMIT 256
#define NAV_NONE -1

new Float:g_nav_node[NAV_LIMIT][3], g_nav_count, g_nav_site[2];
new bool:g_nav_links[NAV_LIMIT][NAV_LIMIT];
new g_nav_path[NAV_LIMIT], g_nav_count_path, g_nav_cursor, g_nav_last_node = NAV_NONE;
new g_nav_block_from = NAV_NONE, g_nav_block_to = NAV_NONE;
new Float:g_nav_block_until, Float:g_nav_retry, Float:g_nav_progress;
new Float:g_nav_dest[3], Float:g_nav_position[3];
new bool:g_nav_active, bool:g_nav_direct;
new g_nav_result;
enum { nav_unavailable, nav_moving, nav_arrived, nav_retrying };

copy_point(Float:dest[3],const Float:source[3])
{
    for(new i=0;i<3;i++) dest[i]=source[i];
}

bool:nav_hull(const Float:from[3],const Float:to[3],trace)
{
    engfunc(EngFunc_TraceHull,from,to,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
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

bool:nav_straight(const Float:from[3],const Float:to[3],trace)
{
    new Float:distance=get_distance_f(from,to);
    if(distance>352.0 || floatabs(from[2]-to[2])>72.0) return false;
    if(!nav_hull(from,to,trace)){
        new Float:a[3], Float:b[3];
        copy_point(a,from);copy_point(b,to);
        a[2]+=18.0;b[2]+=18.0;
        if(!nav_hull(from,a,trace) || !nav_hull(a,b,trace)) return false;
    }
    new Float:sample[3], Float:drop[3], Float:fraction, steps=max(1,floatround(distance/64.0,floatround_ceil));
    for(new i=1;i<=steps;i++){
        for(new k=0;k<3;k++) sample[k]=from[k]+(to[k]-from[k])*float(i)/float(steps);
        sample[2]+=18.0;
        copy_point(drop,sample);drop[2]-=52.0;
        engfunc(EngFunc_TraceHull,sample,drop,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || fraction>=1.0) return false;
    }
    return true;
}

bool:nav_walk(const Float:from[3],const Float:to[3],trace)
{
    new Float:distance=nav_plane_distance(from,to);
    if(distance>352.0 || floatabs(from[2]-to[2])>100.0) return false;
    if(nav_straight(from,to,trace)) return true;
    new steps=max(1,floatround(distance/20.0,floatround_ceil));
    new Float:prior[3], Float:sample[3], Float:drop[3], Float:raised[3], Float:fraction;
    copy_point(prior,from);
    for(new i=1;i<=steps;i++){
        for(new k=0;k<2;k++) sample[k]=from[k]+(to[k]-from[k])*float(i)/float(steps);
        sample[2]=prior[2]+18.0;
        copy_point(drop,sample);drop[2]-=52.0;
        engfunc(EngFunc_TraceHull,sample,drop,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid) || fraction>=1.0) return false;
        get_tr2(trace,TR_vecEndPos,sample);
        sample[2]+=0.5;
        if(!nav_hull(prior,sample,trace)){
            copy_point(raised,prior);raised[2]+=18.0;
            if(!nav_hull(prior,raised,trace)) return false;
            drop[0]=sample[0];drop[1]=sample[1];drop[2]=raised[2];
            if(!nav_hull(raised,drop,trace) || !nav_hull(drop,sample,trace)) return false;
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

load_navigation()
{
    g_nav_site[0]=g_nav_site[1]=NAV_NONE;
    for(new corridor=0;corridor<4;corridor++){
        new path[48];
        formatex(path,charsmax(path),"addons/reflex-lobby/route%d.txt",corridor);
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

nav_reset()
{
    g_nav_count_path=g_nav_cursor=0;
    g_nav_last_node=g_nav_block_from=g_nav_block_to=NAV_NONE;
    g_nav_retry=g_nav_progress=g_nav_block_until=0.0;
    g_nav_active=g_nav_direct=false;
    g_nav_result=nav_unavailable;
}

bool:nav_plan(const Float:from[3],const Float:goal[3],Float:now,trace)
{
    static Float:cost[NAV_LIMIT], parents[NAV_LIMIT], bool:visited[NAV_LIMIT];
    g_nav_count_path=g_nav_cursor=0;
    g_nav_last_node=NAV_NONE;
    g_nav_progress=now;
    copy_point(g_nav_position,from);
    g_nav_retry=now+0.65;
    copy_point(g_nav_dest,goal);
    // Search backwards from the known goal to price alternative attachments
    // under the same graph and legality checks.
    for(new n=0;n<g_nav_count;n++){
        visited[n]=false;
        parents[n]=NAV_NONE;
        cost[n]=nav_walk(g_nav_node[n],goal,trace) ? get_distance_f(g_nav_node[n],goal) : 999999.0;
    }
    for(new i=0;i<g_nav_count;i++){
        new best=NAV_NONE, Float:bestCost=999999.0;
        for(new n=0;n<g_nav_count;n++){
            if(!visited[n] && cost[n]<bestCost){best=n;bestCost=cost[n];}
        }
        if(best==NAV_NONE) break;
        visited[best]=true;
        for(new n=0;n<g_nav_count;n++){
            if(visited[n] || !g_nav_links[best][n]) continue;
            if(now<g_nav_block_until && n==g_nav_block_from && best==g_nav_block_to) continue;
            new Float:link=bestCost+get_distance_f(g_nav_node[best],g_nav_node[n]);
            if(link<cost[n]){cost[n]=link;parents[n]=best;}
        }
    }
    new primary=NAV_NONE,alternate=NAV_NONE;
    new Float:first=999999.0,Float:second=999999.0;
    new zone_goal=equal(g_goal,"objective") && equal(g_reason,"approach_site") && g_site_choice>=0 ? 1+g_site_choice : 0;
    for(new n=0;n<g_nav_count;n++){
        if(cost[n]>=999999.0 || (now<g_nav_block_until && g_nav_block_from==NAV_NONE && n==g_nav_block_to) ||
            !nav_walk(from,g_nav_node[n],trace)) continue;
        new Float:score=cost[n]+get_distance_f(from,g_nav_node[n]);
        if(score<first){
            second=first;alternate=primary;
            first=score;primary=n;
        }else if(score<second){second=score;alternate=n;}
    }
    if(primary==NAV_NONE){
        if(!g_probe && zone_goal && learning_mode()!=LEARN_OFF) learning_count(lr_no_route);
        return false;
    }
    if(g_lr_in_flight && (!zone_goal || g_lr_primary!=primary+1 || g_lr_goal!=zone_goal ||
        get_distance_f(goal,g_episode_goal)>35.0)) finish_approach(lr_replanned,from,now);
    if(zone_goal){
        if(alternate!=NAV_NONE && get_distance_f(g_nav_node[primary],g_nav_node[alternate])<=30.0) alternate=NAV_NONE;
        // Only the disposable training harness arms a single exploratory choice.
        // Both attachments have already passed the same live hull checks.
        new bool:explore=g_lr_explore;
        g_lr_explore=false;
        new bool:use_alternate=explore && !g_lr_in_flight && alternate!=NAV_NONE && second-first<=128.0;
#if defined RC_V2_POLICY_FIXTURE
        new decision[V2Decision], previous_sequence=g_lr_seq;
        if(!g_lr_in_flight && alternate!=NAV_NONE && g_lr_eval_arm>=0)
            use_alternate=learning_v2_select(_:cs_get_user_team(g_reflex),zone_goal,primary+1,
                alternate+1,floatround(first),floatround(second),decision);
#endif
        if(use_alternate){
            new swap=primary;
            new Float:cost_swap=first;
            primary=alternate;first=second;
            alternate=swap;second=cost_swap;
        }
        start_approach(from,goal,now,zone_goal,primary+1,alternate==NAV_NONE ? -1 : alternate+1,
            floatround(first),alternate==NAV_NONE ? -1 : floatround(second));
#if defined RC_V2_POLICY_FIXTURE
        if(decision[v2_bound]){
            // Bind the effect witness to an admitted attempt before using the scored route.
            if(g_lr_in_flight && g_lr_seq==previous_sequence+1) learning_v2_record(decision);
            else primary=decision[v2_primary]-1;
        }
#endif
    }
    new destination=primary;
    while(destination!=NAV_NONE && g_nav_count_path<NAV_LIMIT){
        g_nav_path[g_nav_count_path++]=destination;
        destination=parents[destination];
    }
    for(new i=0;i<g_nav_count_path/2;i++){
        new right=g_nav_count_path-1-i,swap=g_nav_path[i];
        g_nav_path[i]=g_nav_path[right];g_nav_path[right]=swap;
    }
    g_nav_cursor=g_nav_count_path;
    return true;
}

#if defined RC_RECOVERY_DEVELOPMENT
#include "recovery_options.inc"
#endif

bool:nav_motion(const Float:origin[3],const Float:goal[3],Float:now, &Float:yaw,&Float:speed,Float:radius=16.0)
{
    speed=0.0;
    if(nav_at(origin,goal,radius)){
        g_nav_active=g_nav_direct=false;
        g_nav_cursor=0;
        g_nav_result=nav_arrived;
        return true;
    }

    new bool:changed=!g_nav_active || get_distance_f(goal,g_nav_dest)>72.0;
    if(changed){
        nav_reset();
        copy_point(g_nav_dest,goal);
        copy_point(g_nav_position,origin);
        g_nav_active=true;
        g_nav_progress=now;
    }
    if(get_distance_f(origin,g_nav_position)>=7.0){
        copy_point(g_nav_position,origin);
        g_nav_progress=now;
    }
    new trace=create_tr2(), Float:point[3];
    g_nav_result=nav_retrying;
    // Keep an active graph segment until its successor is physically reachable.
    while(g_nav_cursor){
        new node=g_nav_path[g_nav_cursor-1];
        if(!nav_at(origin,g_nav_node[node],26.0)) break;
        if(g_nav_cursor>1){
            if(!nav_walk(origin,g_nav_node[g_nav_path[g_nav_cursor-2]],trace)) break;
        }else if(!nav_walk(origin,goal,trace)) break;
        g_nav_cursor--;
        g_nav_last_node=node;
        g_nav_progress=now;
    }

    if(g_nav_direct || !g_nav_cursor){
        if(now-g_nav_progress<=1.35 && nav_walk(origin,goal,trace)){
            if(!g_nav_direct && !g_probe && equal(g_goal,"objective") && equal(g_reason,"approach_site") &&
                g_site_choice>=0 && !g_lr_in_flight && now>=g_episode_retry && get_distance_f(origin,goal)>=80.0)
                start_approach(origin,goal,now,1+g_site_choice,0,-1,floatround(get_distance_f(origin,goal)),-1);
            g_nav_direct=true;
            copy_point(point,goal);
            g_nav_result=nav_moving;
        }else g_nav_direct=false;
    }
    if(g_nav_result!=nav_moving && g_nav_cursor && now-g_nav_progress<=1.35 &&
        nav_walk(origin,g_nav_node[g_nav_path[g_nav_cursor-1]],trace)){
        copy_point(point,g_nav_node[g_nav_path[g_nav_cursor-1]]);
        g_nav_result=nav_moving;
    }
    if(g_nav_result!=nav_moving && now>=g_nav_retry){
        if(g_nav_cursor){
            g_nav_block_from=g_nav_last_node;
            g_nav_block_to=g_nav_path[g_nav_cursor-1];
            g_nav_block_until=now+4.0;
        }
#if defined RC_RECOVERY_DEVELOPMENT
        recovery_prepare(origin,now,trace);
        new bool:planned=nav_plan(origin,goal,now,trace);
        recovery_route(origin,goal,now,planned);
        if(planned){
#else
        if(nav_plan(origin,goal,now,trace)){
#endif
            copy_point(point,g_nav_node[g_nav_path[g_nav_cursor-1]]);
            g_nav_result=nav_moving;
        }else g_nav_result=nav_unavailable;
    }
    free_tr2(trace);
    if(g_nav_result!=nav_moving) return false;

    new Float:xy=nav_plane_distance(origin,point);
    if(xy<2.0) return false;
    yaw=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
    speed=floatclamp(xy*6.0,65.0,225.0);
    return true;
}
