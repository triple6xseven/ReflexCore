// Dust II corridor graph from the two BSP-validated routes, with live attachment
// and hull-checked links. Nodes describe traversal geometry, not bomb identity.
#define NAV_LIMIT 256
#define NAV_NONE -1

new Float:g_nav_node[NAV_LIMIT][3], g_nav_count, g_nav_site[2];
new bool:g_nav_links[NAV_LIMIT][NAV_LIMIT];
new g_nav_path[NAV_LIMIT], g_nav_count_path, g_nav_cursor, g_nav_last_node = NAV_NONE;
new g_nav_block_from = NAV_NONE, g_nav_block_to = NAV_NONE;
new Float:g_nav_block_until, Float:g_nav_retry, Float:g_nav_best, Float:g_nav_progress;
new Float:g_nav_dest[3];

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

bool:nav_walk(const Float:from[3],const Float:to[3],trace)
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
            if(!g_nav_links[a][b] && get_distance_f(g_nav_node[a],g_nav_node[b])<120.0 &&
                nav_walk(g_nav_node[a],g_nav_node[b],trace) && nav_walk(g_nav_node[b],g_nav_node[a],trace)){
                g_nav_links[a][b]=g_nav_links[b][a]=true;
            }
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
    g_nav_best=999999.0;
}

bool:nav_plan(const Float:from[3],const Float:goal[3],Float:now,trace)
{
    static Float:cost[NAV_LIMIT], parents[NAV_LIMIT], bool:visited[NAV_LIMIT];
    g_nav_count_path=g_nav_cursor=0;
    g_nav_last_node=NAV_NONE;
    g_nav_best=999999.0;
    g_nav_progress=now;
    g_nav_retry=now+0.65;
    copy_point(g_nav_dest,goal);
    if(nav_walk(from,goal,trace)) return true;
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
    new primary=NAV_NONE,alternate=NAV_NONE,without_cost=NAV_NONE;
    new Float:first=999999.0,Float:second=999999.0,Float:base=999999.0;
    new zone_goal=equal(g_goal,"objective") && g_site_choice>=0 && !g_plant_observed ? 1+g_site_choice : 0;
    new side=_:cs_get_user_team(g_reflex);
    for(new n=0;n<g_nav_count;n++){
        if(cost[n]>=999999.0 || !nav_walk(from,g_nav_node[n],trace)) continue;
        new Float:score=cost[n]+get_distance_f(from,g_nav_node[n]);
        if(score<base){base=score;without_cost=n;}
        if(zone_goal) score+=float(learning_penalty(side,zone_goal,n+1))*0.065;
        if(score<first){
            second=first;alternate=primary;
            first=score;primary=n;
        }else if(score<second){second=score;alternate=n;}
    }
    if(primary==NAV_NONE) return false;
    if(zone_goal && primary!=without_cost){
        actor_reason("objective","experience_changed_route");
        server_print("Reflex approach changed baseline_node=%d chosen_node=%d baseline_cost=%.1f chosen_cost=%.1f experience=%s",
            without_cost+1,primary+1,base,first,g_lr_cost_id);
    }
    if(!g_probe && zone_goal && alternate!=NAV_NONE && get_distance_f(g_nav_node[primary],g_nav_node[alternate])>30.0){
        new selected[5],other[5];
        selected[0]=clamp(floatround((cost[primary]+get_distance_f(from,g_nav_node[primary]))*4.0),0,10000);
        other[0]=clamp(floatround((cost[alternate]+get_distance_f(from,g_nav_node[alternate]))*4.0),0,10000);
        selected[3]=learning_penalty(side,zone_goal,primary+1);
        other[3]=learning_penalty(side,zone_goal,alternate+1);
        selected[4]=other[4]=4500;
        if(learning_begin(g_round,g_player_life[g_reflex],g_reflex_userid,side,zone_goal,primary+1,alternate+1,primary+1,selected,other)){
            g_episode_start=g_episode_last_at=now;g_episode_distance=get_distance_f(from,goal);
            g_episode_hp=get_user_health(g_reflex);g_episode_stall=0;
            copy_point(g_episode_goal,goal);
        }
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

bool:nav_motion(const Float:origin[3],const Float:goal[3],Float:now, &Float:yaw,&Float:speed)
{
    new trace=create_tr2(), bool:reachable=false, Float:point[3];
    if(nav_walk(origin,goal,trace)){
        reachable=true;
        copy_point(point,goal);
        g_nav_cursor=g_nav_count_path=0;
    }else{
        if(now>=g_nav_retry && (!g_nav_cursor || get_distance_f(goal,g_nav_dest)>100.0 || now-g_nav_progress>1.3)){
            if(g_nav_cursor && now-g_nav_progress>1.3){
                g_nav_block_from=g_nav_last_node;
                g_nav_block_to=g_nav_path[g_nav_cursor-1];
                g_nav_block_until=now+4.0;
            }
            nav_plan(origin,goal,now,trace);
        }
        if(g_nav_cursor){
            new node=g_nav_path[g_nav_cursor-1];
            if(get_distance_f(origin,g_nav_node[node])<25.0){
                g_nav_last_node=node;
                g_nav_best=999999.0;
                g_nav_progress=now;
                g_nav_cursor--;
                if(g_nav_cursor) node=g_nav_path[g_nav_cursor-1];
            }
            if(g_nav_cursor){
                copy_point(point,g_nav_node[node]);
                reachable=nav_walk(origin,point,trace);
                new Float:distance=get_distance_f(origin,point);
                if(distance+4.0<g_nav_best){g_nav_best=distance;g_nav_progress=now;}
            }
        }
    }
    free_tr2(trace);
    if(!reachable) return false;
    new Float:xy=floatsqroot(floatpower(point[0]-origin[0],2.0)+floatpower(point[1]-origin[1],2.0));
    if(xy>=8.0) yaw=floatatan2(point[1]-origin[1],point[0]-origin[0],degrees);
    speed=xy<24.0 ? 0.0 : (xy<56.0 ? 115.0 : 225.0);
    return true;
}
