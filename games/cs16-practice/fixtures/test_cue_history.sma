// Standalone Pawn VM regression. main returns 0 on success or the failed line.
// The only native used by the production archive is the standard arrayset.
native arrayset(array[],value,size);
#include "reflexcore_lobby_cue_history.inc"

main()
{
    reset_cue_life(1,12,1);
    record_cue_second(cue_shot,2,10);
    record_cue_second(cue_shot,5,10);
    if(g_cues[cue_shot]!=1 || idle_cue_sector(10)!=5) return __LINE__;
    if(idle_cue_sector(14)!=5 || idle_cue_sector(15)!=-1 || idle_cue_sector(9)!=-1) return __LINE__;
    record_cue_second(cue_damage,-1,12);
    if(recall_cue(cue_damage,12,12)!=-1 || idle_cue_sector(12)!=5) return __LINE__;
    reset_cue_life(1,12,1);
    if(idle_cue_sector(12)!=-1 || recall_cue(cue_shot,10,250)!=5) return __LINE__;
    if(recall_cue(cue_shot,10,310)!=5 || recall_cue(cue_shot,10,311)!=-2) return __LINE__;
    if(recall_cue(cue_shot,11,250)!=-2 || recall_cue(cue_shot,10,9)!=-2) return __LINE__;
    record_cue_second(cue_step,1,308);
    if(idle_cue_sector(309)!=1) return __LINE__;
    record_cue_second(cue_shot,7,311);
    if(recall_cue(cue_shot,10,250)!=-2 || idle_cue_sector(312)!=7) return __LINE__;
    set_cue_scope(2,12,1);
    if(recall_cue(cue_shot,311,312)!=-2 || idle_cue_sector(312)!=-1 || g_cues[cue_shot]) return __LINE__;
    record_cue_second(cue_seen,3,314);
    set_cue_scope(2,13,1);
    if(recall_cue(cue_seen,314,315)!=-2) return __LINE__;
    record_cue_second(cue_seen,6,317);
    set_cue_scope(2,13,2);
    if(recall_cue(cue_seen,317,318)!=-2) return __LINE__;
    record_cue_second(cue_ally,5,320);
    if(idle_cue_sector(320)!=-1) return __LINE__;
    reset_cue_life(2,0,0);
    record_cue_second(cue_seen,0,321);
    if(recall_cue(cue_seen,321,321)!=-2) return __LINE__;
    return 0;
}
