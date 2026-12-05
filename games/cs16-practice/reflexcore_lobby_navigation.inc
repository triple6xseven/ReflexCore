// Dust II corridor graph from the two BSP-validated routes, with live attachment
// and hull-checked links. Nodes describe traversal geometry, not bomb identity.
#define NAV_LIMIT 256
#define NAV_NONE -1
#define NAV_RECENT_FAILURES 4

new Float:g_nav_node[NAV_LIMIT][3], g_nav_count, g_nav_site[2], g_nav_ct_site[2];
new bool:g_nav_links[NAV_LIMIT][NAV_LIMIT];
new g_nav_path[NAV_LIMIT], g_nav_count_path, g_nav_cursor, g_nav_last_node = NAV_NONE;
new g_nav_block_from[NAV_RECENT_FAILURES], g_nav_block_to[NAV_RECENT_FAILURES], g_nav_block_next;
new Float:g_nav_block_until[NAV_RECENT_FAILURES], Float:g_nav_retry, Float:g_nav_progress;
new Float:g_nav_dest[3], Float:g_nav_target[3], Float:g_nav_best, Float:g_nav_last_tick;
new bool:g_nav_watch;
new bool:g_nav_active, bool:g_nav_direct;
new g_nav_result;
new g_short_takeoff=NAV_NONE, g_short_rail=NAV_NONE;
new g_short_crate=NAV_NONE, g_short_floor=NAV_NONE;
new Float:g_nav_jump_air_until;
new bool:g_nav_jump_requested;
enum { nav_unavailable, nav_moving, nav_arrived, nav_retrying };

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
    // Waypoint and trace end positions can differ by one unit of floor clearance.
    new bool:descent=from[2]-to[2]>18.0 && from[2]-to[2]<=97.0;
    if(!descent && nav_straight(from,to,trace,actor)) return true;
    new steps=max(1,floatround(distance/20.0,floatround_ceil));
    new Float:prior[3], Float:sample[3], Float:drop[3], Float:raised[3], Float:fraction;
    copy_point(prior,from);
    for(new i=1;i<=steps;i++){
        for(new k=0;k<2;k++) sample[k]=from[k]+(to[k]-from[k])*float(i)/float(steps);
        sample[2]=prior[2]+18.0;
        // A downhill shortcut needs standing support all the way to its
        // landing. Reject pits continuing below that landing and overhangs.
        copy_point(drop,sample);drop[2]-=descent ? 116.0 : 52.0;
        engfunc(EngFunc_TraceHull,sample,drop,IGNORE_MONSTERS,HULL_HUMAN,actor,trace);
        get_tr2(trace,TR_flFraction,fraction);
        if(get_tr2(trace,TR_StartSolid) || get_tr2(trace,TR_AllSolid) || fraction>=1.0) return false;
        get_tr2(trace,TR_vecEndPos,sample);
        if(descent){
            new Float:normal[3];get_tr2(trace,TR_vecPlaneNormal,normal);
            if(normal[2]<0.7 || sample[2]<to[2]-12.0 || prior[2]-sample[2]>97.0) return false;
        }
        sample[2]+=0.5;
        if(!nav_hull(prior,sample,trace,actor)){
            if(descent && prior[2]-sample[2]>18.0){
                copy_point(raised,sample);raised[2]=prior[2];
                if(!nav_hull(prior,raised,trace,actor) || !nav_hull(raised,sample,trace,actor)) return false;
                copy_point(prior,sample);
                continue;
            }
            copy_point(raised,prior);raised[2]+=18.0;
            if(!nav_hull(prior,raised,trace,actor)) return false;
            drop[0]=sample[0];drop[1]=sample[1];drop[2]=raised[2];
            if(!nav_hull(raised,drop,trace,actor) || !nav_hull(drop,sample,trace,actor)) return false;
        }
        copy_point(prior,sample);
    }
    return floatabs(prior[2]-to[2])<=28.0;
}

nav_add(const Float:point[3],Float:tolerance=12.0)
{
    for(new n=0;n<g_nav_count;n++) if(get_distance_f(point,g_nav_node[n])<=tolerance) return n;
    if(g_nav_count>=NAV_LIMIT) return NAV_NONE;
    copy_point(g_nav_node[g_nav_count],point);
    return g_nav_count++;
}

// Surveyed standing-hull coordinates for the catwalk railing, crate and lower
// tunnel stairs. They extend the graph; goal selection still prices all routes.
new const Float:SHORT_TUNNEL[][3]={
    {-196.0,1424.0,36.05}, {-252.0,1424.0,68.05}, {-320.0,1424.0,4.05},
    {-440.0,1424.0,-91.95}, {-656.0,1400.0,-75.95}, {-872.0,1400.0,-75.95},
    {-944.0,1400.0,-75.95}, {-1040.0,1304.0,-75.95}, {-1064.0,1280.0,-75.95},
    {-1112.0,1208.0,-43.95}, {-1136.0,1184.0,-27.95}, {-1136.0,1160.0,-11.95},
    {-1136.0,1136.0,4.05}, {-1160.0,1112.0,20.05}, {-1376.0,1112.0,68.05},
    {-1592.0,1112.0,68.05}, {-1744.0,1192.0,68.05}
};

bool:nav_rail_clear(const Float:from[3],trace)
{
    new Float:rise=SHORT_TUNNEL[1][2]-from[2];
    if(rise>35.0 || rise< -16.0 || nav_plane_distance(from,SHORT_TUNNEL[1])>84.0) return false;
    new Float:up[3], Float:over[3], Float:below[3], Float:f, Float:land[3], Float:normal[3];
    copy_point(up,from);
    up[2]=floatmax(from[2],SHORT_TUNNEL[0][2]+43.0);
    copy_point(over,SHORT_TUNNEL[1]);over[2]=up[2];
    if(!nav_hull(from,up,trace) || !nav_hull(up,over,trace)) return false;
    copy_point(below,SHORT_TUNNEL[1]);below[2]-=4.0;
    engfunc(EngFunc_TraceHull,over,below,IGNORE_MONSTERS,HULL_HUMAN,g_reflex,trace);
    get_tr2(trace,TR_flFraction,f);get_tr2(trace,TR_vecEndPos,land);get_tr2(trace,TR_vecPlaneNormal,normal);
    return !get_tr2(trace,TR_StartSolid) && !get_tr2(trace,TR_AllSolid) && f<1.0 &&
        normal[2]>=0.7 && floatabs(land[2]-SHORT_TUNNEL[1][2])<2.0;
}

nav_add_short_tunnel(trace)
{
    new map[32],digest[65];
    get_mapname(map,charsmax(map));
    if(!is_dedicated_server() || !equal(map,"de_dust2") || !g_nav_count ||
        g_nav_count+sizeof SHORT_TUNNEL>NAV_LIMIT) return;
    hash_file("maps/de_dust2.bsp",Hash_Sha256,digest,charsmax(digest));
    if(!equali(digest,"15945389528d113562ede0a2c80647ebfa799079ed1c05a25379bcf84e4e9286")) return;
    new previous=NAV_NONE;
    for(new i=0;i<sizeof SHORT_TUNNEL;i++){
        // Preserve the measured landing centers on the narrow parts of
        // this connector even if a nearby route node is already present.
        new node=nav_add(SHORT_TUNNEL[i],i<=3 ? 0.5 : 12.0);
        if(i==0) g_short_takeoff=node;
        if(i==2) g_short_crate=node;
        if(i==3) g_short_floor=node;
        if(i==1){
            g_short_rail=node;
            g_nav_links[previous][node]=nav_rail_clear(g_nav_node[previous],trace);
        }else if(previous!=NAV_NONE){
            g_nav_links[previous][node]=nav_walk(g_nav_node[previous],g_nav_node[node],trace);
            g_nav_links[node][previous]=i>3 && nav_walk(g_nav_node[node],g_nav_node[previous],trace);
        }
        previous=node;
    }
}

bool:nav_is_rail_leg(from,to){
    return g_short_takeoff!=NAV_NONE && from==g_short_takeoff && to==g_short_rail;
}

bool:nav_is_one_way_reverse(from,to)
{
    if(g_short_crate==NAV_NONE || g_short_floor==NAV_NONE) return false;
    return (from==g_short_crate && to==g_short_rail) ||
        (from==g_short_floor && to==g_short_crate);
}

bool:nav_is_short_drop(from,to)
{
    if(g_short_crate==NAV_NONE || g_short_floor==NAV_NONE) return false;
    return (from==g_short_rail && to==g_short_crate) ||
        (from==g_short_crate && to==g_short_floor);
}

load_navigation(const routeRoot[]="addons/reflex-lobby")
{
    g_nav_site[0]=g_nav_site[1]=NAV_NONE;
    g_nav_ct_site[0]=g_nav_ct_site[1]=NAV_NONE;
    new trace=create_tr2();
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
                // A corridor recorded forwards may contain a step down.
                // Do not infer the reverse climb from its forward record.
                if(g_nav_node[prior][2]-point[2]<=18.0 || nav_walk(point,g_nav_node[prior],trace))
                    g_nav_links[node][prior]=true;
            }
            prior=node;
        }
        fclose(file);
        if(corridor<2) g_nav_site[corridor]=prior;
        else g_nav_ct_site[corridor-2]=prior;
    }
    nav_add_short_tunnel(trace);
    for(new a=0;a<g_nav_count;a++){
        for(new b=a+1;b<g_nav_count;b++){
            if(g_nav_links[a][b] && g_nav_links[b][a]) continue;
            if(get_distance_f(g_nav_node[a],g_nav_node[b])<120.0){
                if(!g_nav_links[a][b] && !nav_is_one_way_reverse(a,b))
                    g_nav_links[a][b]=nav_walk(g_nav_node[a],g_nav_node[b],trace);
                if(!g_nav_links[b][a] && !nav_is_one_way_reverse(b,a))
                    g_nav_links[b][a]=nav_walk(g_nav_node[b],g_nav_node[a],trace);
            }else{
                new high=g_nav_node[a][2]>g_nav_node[b][2] ? a : b, low=high==a ? b : a;
                new Float:drop=g_nav_node[high][2]-g_nav_node[low][2];
                if(!g_nav_links[high][low] && drop>18.0 && drop<=97.0 && nav_plane_distance(g_nav_node[high],g_nav_node[low])<=192.0)
                    g_nav_links[high][low]=nav_walk(g_nav_node[high],g_nav_node[low],trace);
            }
        }
    }
    free_tr2(trace);
    server_print("Lobby navigation vertices=%d",g_nav_count);
}

nav_team_site(CsTeams:team,site)
{
    if(team==CS_TEAM_CT && g_nav_ct_site[site]!=NAV_NONE) return g_nav_ct_site[site];
    return g_nav_site[site];
}

nav_clear_path()
{
    g_nav_count_path=g_nav_cursor=0;
    g_nav_last_node=NAV_NONE;
    g_nav_retry=g_nav_progress=g_nav_jump_air_until=0.0;
    g_nav_active=g_nav_direct=g_nav_watch=g_nav_jump_requested=false;
    g_nav_result=nav_unavailable;
}

nav_reset()
{
    nav_clear_path();
    g_nav_block_next=0;
    for(new n=0;n<NAV_RECENT_FAILURES;n++) g_nav_block_until[n]=0.0;
}

bool:nav_recent_failure(from,to,Float:now)
{
    for(new n=0;n<NAV_RECENT_FAILURES;n++)
        if(now<g_nav_block_until[n] && from==g_nav_block_from[n] && to==g_nav_block_to[n]) return true;
    return false;
}

nav_remember_failure(from,to,Float:now)
{
    new slot=g_nav_block_next;
    for(new n=0;n<NAV_RECENT_FAILURES;n++){
        if(now<g_nav_block_until[n] && from==g_nav_block_from[n] && to==g_nav_block_to[n]){
            slot=n;
            break;
        }
    }
    g_nav_block_from[slot]=from;
    g_nav_block_to[slot]=to;
    g_nav_block_until[slot]=now+4.0;
    if(slot==g_nav_block_next) g_nav_block_next=(slot+1)%NAV_RECENT_FAILURES;
}

nav_goal_costs(const Float:goal[3],trace,Float:cost[NAV_LIMIT],parents[NAV_LIMIT],actor,blocked_from,blocked_to,Float:now=0.0)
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
            if(actor!=g_reflex && nav_is_rail_leg(n,best)) continue;
            if((n==blocked_from && best==blocked_to) || (now>0.0 && nav_recent_failure(n,best,now))) continue;
            new Float:link=bestCost+get_distance_f(g_nav_node[best],g_nav_node[n]);
            if(link<cost[n]){cost[n]=link;parents[n]=best;}
        }
    }
}

bool:nav_plan(const Float:from[3],const Float:goal[3],Float:now,trace)
{
    static Float:cost[NAV_LIMIT], parents[NAV_LIMIT];
    g_nav_count_path=g_nav_cursor=0;
    g_nav_last_node=NAV_NONE;
    g_nav_progress=now;
    g_nav_watch=false;
    g_nav_retry=now+0.65;
    copy_point(g_nav_dest,goal);
    // Price attachments by searching backwards from the goal.
    nav_goal_costs(goal,trace,cost,parents,g_reflex,NAV_NONE,NAV_NONE,now);
    new primary=NAV_NONE,alternate=NAV_NONE;
    new Float:first=999999.0,Float:second=999999.0;
    new zone_goal=equal(g_goal,"objective") && equal(g_reason,"approach_site") && g_site_choice>=0 ? 1+g_site_choice : 0;
    for(new n=0;n<g_nav_count;n++){
        if(cost[n]>=999999.0 || nav_recent_failure(NAV_NONE,n,now)) continue;
        new Float:attach=get_distance_f(from,g_nav_node[n]);
        if(nav_plane_distance(from,g_nav_node[n])<2.0){
            // A start already on a waypoint can depart along its graph edge.
            // A waypoint above/below the actor or without a successor cannot.
            if(attach>=2.0 || parents[n]==NAV_NONE) continue;
        }else if(!nav_walk(from,g_nav_node[n],trace)) continue;
        new Float:score=cost[n]+attach;
        if(score<first){
            second=first;alternate=primary;
            first=score;primary=n;
        }else if(score<second){second=score;alternate=n;}
    }
    if(primary==NAV_NONE){
        if(equal(g_reason,"searching_sites")) trace_retake("no_attachment",from);
        if(!g_probe && zone_goal && learning_mode()!=LEARN_OFF) learning_count(lr_no_route);
        return false;
    }
    if(equal(g_reason,"searching_sites")) trace_retake("attachment",from,-1.0,-1.0,primary,parents[primary]);
    if(g_lr_in_flight && (!zone_goal || g_lr_primary!=primary+1 || g_lr_goal!=zone_goal ||
        get_distance_f(goal,g_episode_goal)>35.0)) finish_approach(lr_replanned,from,now);
    if(zone_goal){
        if(alternate!=NAV_NONE && get_distance_f(g_nav_node[primary],g_nav_node[alternate])<=30.0) alternate=NAV_NONE;
        start_approach(from,goal,now,zone_goal,primary+1,alternate==NAV_NONE ? -1 : alternate+1,
            floatround(first),alternate==NAV_NONE ? -1 : floatround(second));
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

bool:nav_motion(const Float:origin[3],const Float:goal[3],Float:now, &Float:yaw,&Float:speed,Float:radius=16.0)
{
    speed=0.0;
    if(nav_at(origin,goal,radius)){
        g_nav_active=g_nav_direct=g_nav_watch=false;
        g_nav_cursor=0;
        g_nav_result=nav_arrived;
        return true;
    }

    new bool:changed=!g_nav_active || get_distance_f(goal,g_nav_dest)>72.0;
    if(changed){
        nav_clear_path();
        copy_point(g_nav_dest,goal);
        g_nav_active=true;
        g_nav_progress=now;
    }
    // Movement sideways against a corner is not progress toward the issued leg.
    // Suspend the stall clock while contact or another intent owns movement.
    if(now-g_nav_last_tick>0.35) g_nav_watch=false;
    g_nav_last_tick=now;
    new Float:remaining=get_distance_f(origin,g_nav_target);
    if(!g_nav_watch || remaining+7.0<=g_nav_best){
        g_nav_best=remaining;
        g_nav_progress=now;
    }
    new trace=create_tr2(), Float:point[3];
    g_nav_result=nav_retrying;
    // Keep an active graph segment until its successor is physically reachable.
    while(g_nav_cursor){
        new node=g_nav_path[g_nav_cursor-1];
        new bool:rail=nav_is_rail_leg(g_nav_last_node,node);
        new bool:drop=nav_is_short_drop(g_nav_last_node,node);
        new Float:reach=rail ? 11.0 : (node==g_short_takeoff ? 12.0 : (drop ? 16.0 : 26.0));
        if(!nav_at(origin,g_nav_node[node],reach)) break;
        // Confirm the landing before chaining another downhill leg.
        if((rail || drop) && (!(pev(g_reflex,pev_flags)&FL_ONGROUND) ||
            floatabs(origin[2]-g_nav_node[node][2])>4.0)) break;
        if(g_nav_cursor>1){
            new next=g_nav_path[g_nav_cursor-2];
            if(nav_is_rail_leg(node,next)){
                if(!nav_rail_clear(origin,trace)) break;
            }else if(!nav_walk(origin,g_nav_node[next],trace)) break;
        }else if(!nav_walk(origin,goal,trace)) break;
        trace_tactic(rail ? "rail_landing" : (drop ? "drop_landing" : "route_segment"),origin,g_nav_node[node]);
        g_nav_cursor--;
        g_nav_last_node=node;
        g_nav_jump_air_until=0.0;
        g_nav_progress=now;
        g_nav_watch=false;
    }

    if(g_nav_direct || !g_nav_cursor){
        if(now-g_nav_progress<=1.35 && nav_plane_distance(origin,goal)>=2.0 && nav_walk(origin,goal,trace)){
            if(!g_nav_direct && equal(g_reason,"searching_sites")) trace_retake("direct_leg",origin);
            if(!g_nav_direct && !g_probe && equal(g_goal,"objective") && equal(g_reason,"approach_site") &&
                g_site_choice>=0 && !g_lr_in_flight && now>=g_episode_retry && get_distance_f(origin,goal)>=80.0)
                start_approach(origin,goal,now,1+g_site_choice,0,-1,floatround(get_distance_f(origin,goal)),-1);
            g_nav_direct=true;
            copy_point(point,goal);
            g_nav_result=nav_moving;
        }else g_nav_direct=false;
    }
    new bool:rail_leg=g_nav_cursor>0 && nav_is_rail_leg(g_nav_last_node,g_nav_path[g_nav_cursor-1]);
    if(rail_leg && now-g_nav_progress<=1.35){
        new bool:grounded=(pev(g_reflex,pev_flags)&FL_ONGROUND)!=0;
        if(grounded && nav_rail_clear(origin,trace)){
            copy_point(point,g_nav_node[g_short_rail]);
            g_nav_result=nav_moving;
            g_nav_jump_requested=origin[2]<point[2]-3.0;
        }else if(!grounded && now<g_nav_jump_air_until){
            // After a verified takeoff preserve the same landing target
            // while airborne, even when the standing trace no longer fits.
            copy_point(point,g_nav_node[g_short_rail]);
            g_nav_result=nav_moving;
        }
        if(g_nav_result==nav_moving && !grounded && nav_plane_distance(origin,point)<=8.0){
            free_tr2(trace);
            return true;
        }
    }
    if(g_nav_result!=nav_moving && g_nav_cursor && now-g_nav_progress<=1.35 &&
        nav_plane_distance(origin,g_nav_node[g_nav_path[g_nav_cursor-1]])>=2.0 &&
        nav_walk(origin,g_nav_node[g_nav_path[g_nav_cursor-1]],trace)){
        copy_point(point,g_nav_node[g_nav_path[g_nav_cursor-1]]);
        g_nav_result=nav_moving;
    }
    if(g_nav_result!=nav_moving && now>=g_nav_retry){
        if(g_nav_cursor){
            new blocked=g_nav_path[g_nav_cursor-1];
            nav_remember_failure(g_nav_last_node,blocked,now);
            trace_tactic("directed_leg_failed",origin,g_nav_node[blocked]);
        }
        if(nav_plan(origin,goal,now,trace)){
            copy_point(point,g_nav_node[g_nav_path[g_nav_cursor-1]]);
            g_nav_result=nav_moving;
            if(get_distance_f(origin,point)<2.0){
                // Advance the already reached node on the next tactical tick,
                // where the outgoing edge (including a rail jump) is checked.
                free_tr2(trace);
                return true;
            }
        }else g_nav_result=nav_unavailable;
    }
    free_tr2(trace);
    if(g_nav_result!=nav_moving) return false;

    new Float:xy=nav_plane_distance(origin,point);
    if(xy<2.0) return false;
    if(!g_nav_watch || get_distance_f(point,g_nav_target)>8.0){
        copy_point(g_nav_target,point);
        g_nav_best=get_distance_f(origin,point);
        g_nav_progress=now;
        g_nav_watch=true;
    }
    yaw=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
    speed=rail_leg ? floatclamp(xy*4.0,48.0,155.0) : floatclamp(xy*6.0,65.0,225.0);
    return true;
}
