// The same production search runs over a five-node graph without engine natives.
#include <float>
#define PLAYER_LIMIT 2
#define NAV_LIMIT 5
#define NAV_NONE -1
new g_nav_count=NAV_LIMIT, Float:g_nav_node[NAV_LIMIT][3], bool:g_nav_links[NAV_LIMIT][NAV_LIMIT];
bool:nav_walk(const Float:point[3],const Float:goal[3],trace,actor) {
    return trace==0 && actor>0 && point[0]==goal[0];
}
Float:get_distance_f(const Float:a[3],const Float:b[3]) {
    return a[0]==b[0] ? 0.0 : 1.0;
}
#include "reflexcore_lobby_path.inc"

next_node(actor,Float:now) {
    new Float:cost[NAV_LIMIT], parents[NAV_LIMIT];
    nav_goal_costs(g_nav_node[4],0,cost,parents,actor,now);
    return parents[0];
}

main() {
    // All three detours are equal. A tie falls to the earlier node.
    g_nav_node[1][0]=1.0; g_nav_node[2][0]=2.0;
    g_nav_node[3][0]=3.0; g_nav_node[4][0]=4.0;
    for(new n=1;n<=3;n++) g_nav_links[0][n]=g_nav_links[n][4]=true;
    if(next_node(1,0.5)!=1) return __LINE__;
    nav_remember_failure(1,0,1,1.0);
    if(next_node(1,1.1)!=2 || nav_recent_failure(1,1,0,1.1)) return __LINE__;
    nav_remember_failure(1,0,2,2.0);
    if(next_node(1,2.1)!=3) return __LINE__;
    if(next_node(2,2.1)!=1 || next_node(1,-1.0)!=1) return __LINE__;
    nav_remember_failure(1,NAV_NONE,3,2.2);
    if(next_node(1,2.3)!=3 || !nav_recent_failure(1,NAV_NONE,3,2.3)) return __LINE__;
    if(next_node(1,5.0)!=1 || !nav_recent_failure(1,0,2,5.0)) return __LINE__;
    nav_remember_failure(1,0,1,5.1);
    nav_remember_failure(1,0,2,5.2);
    nav_remember_failure(1,0,3,5.3);
    if(next_node(1,5.4)!=NAV_NONE || !nav_recent_failure(1,NAV_NONE,3,5.4)) return __LINE__;
    nav_remember_failure(1,4,0,5.5);
    if(nav_recent_failure(1,NAV_NONE,3,5.6) || next_node(1,5.6)!=NAV_NONE) return __LINE__;
    nav_remember_failure(2,0,1,5.8);
    nav_forget_failures(1);
    if(next_node(1,6.0)!=1 || next_node(2,6.0)!=2) return __LINE__;
    return 0;
}
