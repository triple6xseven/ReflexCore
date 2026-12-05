// Offline module test. Site 0 and site 1 stand for independently priced paths.
#include "reflexcore_lobby.sma"

main()
{
    // Ordinary patrol still varies equally useful routes. A planted objective
    // uses the shorter route even when both sites are within the patrol band.
    if(site_by_cost(1000.0,1200.0,3,false)!=1) return __LINE__;
    if(site_by_cost(1000.0,1200.0,3,true)!=0) return __LINE__;
    if(site_by_cost(1200.0,1000.0,2,true)!=1) return __LINE__;
    if(site_by_cost(600.0,600.0,3,true)!=1) return __LINE__;
    if(site_by_cost(999999.0,1600.0,2,true)!=1) return __LINE__;
    if(site_by_cost(1600.0,999999.0,3,true)!=0) return __LINE__;
    if(site_by_cost(999999.0,999999.0,3,true)!=1) return __LINE__;
    if(site_by_cost(0.0,250.0,3,true)!=0) return __LINE__;
    nav_reset();
    nav_remember_failure(10,11,1.0);
    nav_remember_failure(11,12,2.0);
    nav_clear_path();
    if(!nav_recent_failure(10,11,4.0) || !nav_recent_failure(11,12,4.0)) return __LINE__;
    if(nav_recent_failure(11,10,4.0) || nav_recent_failure(10,11,5.0)) return __LINE__;
    g_short_rail=12;
    g_short_crate=13;
    g_short_floor=14;
    if(!nav_is_short_drop(12,13) || !nav_is_short_drop(13,14)) return __LINE__;
    if(!nav_is_one_way_reverse(13,12) || !nav_is_one_way_reverse(14,13)) return __LINE__;
    if(nav_is_short_drop(13,12) || nav_is_one_way_reverse(12,13)) return __LINE__;
    nav_reset();
    if(nav_recent_failure(11,12,4.0)) return __LINE__;
    return 0;
}
