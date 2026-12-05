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
    return 0;
}
