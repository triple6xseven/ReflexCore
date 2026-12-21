// Failures are directed edges for one actor's current route. NAV_NONE as
// the source means a failed attachment, not a ban on reaching that node.
#define NAV_RECENT_FAILURES 4
enum NavFailure { failure_from, failure_to, Float:failure_until };
new g_nav_failed[PLAYER_LIMIT+1][NAV_RECENT_FAILURES][NavFailure];

nav_forget_failures(actor)
{
    for(new n=0;n<NAV_RECENT_FAILURES;n++) g_nav_failed[actor][n][failure_until]=0.0;
}

bool:nav_recent_failure(actor,from,to,Float:now)
{
    for(new n=0;n<NAV_RECENT_FAILURES;n++)
        if(now<g_nav_failed[actor][n][failure_until] &&
           from==g_nav_failed[actor][n][failure_from] && to==g_nav_failed[actor][n][failure_to]) return true;
    return false;
}

nav_remember_failure(actor,from,to,Float:now)
{
    new slot=0;
    for(new n=0;n<NAV_RECENT_FAILURES;n++){
        if(now<g_nav_failed[actor][n][failure_until] &&
           from==g_nav_failed[actor][n][failure_from] && to==g_nav_failed[actor][n][failure_to]){
            slot=n;
            break;
        }
        if(g_nav_failed[actor][n][failure_until]<g_nav_failed[actor][slot][failure_until]) slot=n;
    }
    g_nav_failed[actor][slot][failure_from]=from;
    g_nav_failed[actor][slot][failure_to]=to;
    g_nav_failed[actor][slot][failure_until]=now+4.0;
}

// Search backwards from the goal. The independent manual pilot has no
// teammate route to consult and passes a negative sample time.
nav_goal_costs(const Float:goal[3],trace,Float:cost[NAV_LIMIT],parents[NAV_LIMIT],actor,Float:now)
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
            if(now>=0.0 && nav_recent_failure(actor,n,best,now)) continue;
            new Float:link=bestCost+get_distance_f(g_nav_node[best],g_nav_node[n]);
            if(link<cost[n]){cost[n]=link;parents[n]=best;}
        }
    }
}
