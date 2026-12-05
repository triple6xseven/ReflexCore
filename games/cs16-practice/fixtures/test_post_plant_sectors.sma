// Offline module test for open observation sectors and rear cover ranking.
#include "reflexcore_lobby.sma"

main()
{
    new primary,secondary;
    new bool:blocked[8]={true,true,true,true,true,true,true,true};
    if(defense_local_sectors(blocked,primary,secondary)!=-1 || primary!=-1 || secondary!=-1) return __LINE__;

    blocked[2]=false;
    if(defense_local_sectors(blocked,primary,secondary)!=276 || primary!=2 || secondary!=-1) return __LINE__;

    new bool:protected[8]={false,false,false,false,true,true,true,false};
    if(defense_local_sectors(protected,primary,secondary)!=276 || primary!=1 || secondary!=3) return __LINE__;

    new bool:open[8];
    if(defense_local_sectors(open,primary,secondary)!=0 || primary!=0 || secondary!=4) return __LINE__;
    new Float:hold[3]={24.0,12.0,36.0},Float:safe[3]={102.0,12.0,36.0};
    reset_defense();
    if(defense_failure_cost(hold,10.0)!=0.0) return __LINE__;
    remember_defense_failure(hold,10.0);
    if(defense_failure_cost(hold,11.0)<180.0 || defense_failure_cost(safe,11.0)!=0.0) return __LINE__;
    if(defense_failure_cost(hold,22.0)!=0.0) return __LINE__;
    remember_defense_failure(hold,26.0);
    reset_defense();
    if(defense_failure_cost(hold,27.0)!=0.0) return __LINE__;
    return 0;
}
