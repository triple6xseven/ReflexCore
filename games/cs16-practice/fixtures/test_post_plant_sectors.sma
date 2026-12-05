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
    return 0;
}
