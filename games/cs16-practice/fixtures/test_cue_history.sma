// Standalone Pawn VM regression. main returns 0 on success or the failed line.
// The production cue archive uses standard float and arrayset natives.
#include <float>
native arrayset(array[],value,size);
#define PLAYER_LIMIT 32
#include "reflexcore_lobby_cue_history.inc"

main()
{
    new first[ActorCueScope]={1,12,4,1,1},second[ActorCueScope]={32,21,3,1,2};
    new Float:origin[3]={10.0,20.0,30.0},Float:other[3]={40.0,50.0,60.0},Float:anchor[3];
    reset_cue_life(first);
    record_cue_second(first,cue_shot,2,10,origin);
    record_cue_second(first,cue_shot,5,10,origin);
    if(cue_seconds(first,cue_shot)!=1 || idle_cue_sector(first,10,anchor)!=5) return __LINE__;
    if(_:anchor[0]!=_:origin[0] || _:anchor[1]!=_:origin[1] || _:anchor[2]!=_:origin[2]) return __LINE__;
    if(idle_cue_sector(first,14,anchor)!=5 || idle_cue_sector(first,15,anchor)!=-1 ||
        idle_cue_sector(first,9,anchor)!=-1) return __LINE__;
    record_cue_second(first,cue_damage,-1,12);
    if(recall_cue(first,cue_damage,12,12)!=-1 || idle_cue_sector(first,12,anchor)!=5) return __LINE__;

    reset_cue_life(second);
    if(recall_cue(second,cue_shot,10,12)!=-2) return __LINE__;
    record_cue_second(second,cue_shot,3,10,other);
    if(idle_cue_sector(second,12,anchor)!=3 || _:anchor[0]!=_:other[0] || _:anchor[1]!=_:other[1] ||
        _:anchor[2]!=_:other[2]) return __LINE__;
    if(idle_cue_sector(first,12,anchor)!=5 || _:anchor[0]!=_:origin[0] ||
        cue_seconds(second,cue_damage)!=0) return __LINE__;

    new stale[ActorCueScope]={1,12,4,1,1};
    first[cue_life]++;
    reset_cue_life(first);
    if(idle_cue_sector(first,12,anchor)!=-1 || recall_cue(first,cue_shot,10,250)!=5) return __LINE__;
    record_cue_second(stale,cue_shot,1,13,other);
    if(set_cue_scope(stale) || recall_cue(stale,cue_shot,10,250)!=-2 ||
        recall_cue(first,cue_shot,13,13)!=-2 || idle_cue_sector(second,12,anchor)!=3) return __LINE__;
    if(recall_cue(first,cue_shot,10,310)!=5 || recall_cue(first,cue_shot,10,311)!=-2) return __LINE__;
    if(recall_cue(first,cue_shot,11,250)!=-2 || recall_cue(first,cue_shot,10,9)!=-2) return __LINE__;
    record_cue_second(first,cue_step,1,308,origin);
    if(idle_cue_sector(first,309,anchor)!=1) return __LINE__;
    record_cue_second(first,cue_shot,7,311,origin);
    if(recall_cue(first,cue_shot,10,250)!=-2 || idle_cue_sector(first,312,anchor)!=7) return __LINE__;
    first[cue_round]++;
    set_cue_scope(first);
    if(recall_cue(first,cue_shot,311,312)!=-2 || idle_cue_sector(first,312,anchor)!=-1 ||
        cue_seconds(first,cue_shot)) return __LINE__;

    record_cue_second(first,cue_seen,3,314,origin);
    first[cue_userid]=13;
    first[cue_life]++;
    set_cue_scope(first);
    if(recall_cue(first,cue_seen,314,315)!=-2) return __LINE__;
    record_cue_second(stale,cue_seen,6,317,other);
    if(recall_cue(first,cue_seen,317,318)!=-2) return __LINE__;
    record_cue_second(first,cue_seen,6,318,origin);
    first[cue_team]=2;
    set_cue_scope(first);
    if(recall_cue(first,cue_seen,318,319)!=-2) return __LINE__;
    record_cue_second(first,cue_ally,5,320);
    if(idle_cue_sector(first,320,anchor)!=-1 || recall_cue(second,cue_shot,10,12)!=3) return __LINE__;
    retire_cue_owner(first[cue_slot],12);
    if(recall_cue(first,cue_ally,320,321)!=5) return __LINE__;
    retire_cue_owner(first[cue_slot],first[cue_userid]);
    record_cue_second(first,cue_seen,2,321,origin);
    if(recall_cue(first,cue_ally,320,321)!=-2 || idle_cue_sector(first,321,anchor)!=-1 ||
        recall_cue(second,cue_shot,10,12)!=3) return __LINE__;

    new listener[ActorCueScope]={1,14,2,8,2}, neighbor[ActorCueScope]={32,21,3,1,2}, sector=-1;
    reset_cue_life(listener);
    if(heard_motor_delay(listener)!=-1 || use_heard_sector(listener,9.0,sector)!=-1 ||
        record_heard_sector(listener,cue_seen,0,10.0) || record_heard_sector(listener,cue_step,8,10.0)) return __LINE__;
    if(!record_heard_sector(listener,cue_shot,2,10.0) || !record_heard_sector(neighbor,cue_step,4,10.1) ||
        record_heard_sector(listener,cue_step,7,10.25) || record_heard_sector(listener,cue_step,7,9.5)) return __LINE__;
    if(use_heard_sector(listener,9.9,sector)!=-1 || use_heard_sector(listener,10.2,sector)!=cue_shot ||
        sector!=2 || heard_motor_delay(listener)!=200 || heard_motor_delay(neighbor)!=-1) return __LINE__;
    if(use_heard_sector(neighbor,10.3,sector)!=cue_step || sector!=4 || heard_motor_delay(neighbor)!=200 ||
        use_heard_sector(listener,10.6,sector)!=cue_shot || heard_motor_delay(listener)!=200 ||
        use_heard_sector(listener,10.91,sector)!=-1) return __LINE__;
    if(!record_heard_sector(listener,cue_step,6,11.0) || heard_motor_delay(listener)!=-1 ||
        use_heard_sector(listener,11.2,sector)!=cue_step || sector!=6) return __LINE__;
    new prior_listener[ActorCueScope]={1,14,2,8,2};
    listener[cue_life]++;
    reset_cue_life(listener);
    if(record_heard_sector(prior_listener,cue_shot,7,11.21) || use_heard_sector(prior_listener,11.3,sector)!=-1 ||
        use_heard_sector(listener,11.3,sector)!=-1 || heard_motor_delay(listener)!=-1 ||
        use_heard_sector(neighbor,10.7,sector)!=cue_step || sector!=4) return __LINE__;
    if(!record_heard_sector(listener,cue_shot,3,11.3)) return __LINE__;
    retire_cue_owner(listener[cue_slot],listener[cue_userid]);
    listener[cue_userid]++;
    if(!set_cue_scope(listener) || use_heard_sector(listener,11.4,sector)!=-1 || heard_motor_delay(listener)!=-1) return __LINE__;
    if(!record_heard_sector(listener,cue_shot,1,11.4)) return __LINE__;
    listener[cue_team]=1;
    if(!set_cue_scope(listener) || use_heard_sector(listener,11.5,sector)!=-1 ||
        !record_heard_sector(listener,cue_step,2,11.5)) return __LINE__;
    listener[cue_round]++;
    if(!set_cue_scope(listener) || use_heard_sector(listener,11.6,sector)!=-1 ||
        heard_motor_delay(listener)!=-1 || heard_motor_delay(neighbor)!=200) return __LINE__;

    new prior_observer[ActorCueScope];
    for(new ActorCueScope:field=cue_slot;field<ActorCueScope;field++) prior_observer[field]=listener[field];
    if(update_visible_contact(listener,4,50,5,origin,20.0)!=contact_acquired ||
        update_visible_contact(neighbor,9,92,3,other,20.0)!=contact_acquired ||
        !contact_matches(listener,4,50,5) || !contact_matches(neighbor,9,92,3) ||
        contact_matches(listener,9,92,3) || contact_matches(neighbor,4,50,5)) return __LINE__;
    if(update_visible_contact(listener,4,50,5,other,21.0)!=contact_unchanged ||
        g_actor_contact[1][contact_acquired_at]!=20.0 || g_actor_contact[1][contact_observed_at]!=21.0 ||
        _:g_actor_contact[1][contact_point][0]!=_:other[0]) return __LINE__;
    if(update_visible_contact(listener,0,0,0,origin,20.5)!=contact_rejected ||
        update_visible_contact(listener,4,50,5,origin,21.0)!=contact_rejected ||
        !contact_matches(listener,4,50,5)) return __LINE__;
    if(update_visible_contact(listener,4,50,6,origin,22.0)!=contact_acquired ||
        contact_matches(listener,4,50,5) || !contact_matches(listener,4,50,6) ||
        g_actor_contact[1][contact_acquired_at]!=22.0) return __LINE__;
    if(update_visible_contact(listener,4,51,6,other,23.0)!=contact_acquired ||
        contact_matches(listener,4,50,6) || !contact_matches(listener,4,51,6) ||
        g_actor_contact[1][contact_acquired_at]!=23.0) return __LINE__;
    if(update_visible_contact(listener,0,0,0,origin,24.0)!=contact_lost ||
        contact_matches(listener,4,51,6) || g_actor_contact[1][contact_acquired_at]!=0.0 ||
        g_actor_contact[1][contact_observed_at]!=23.0 || _:g_actor_contact[1][contact_point][0]!=_:other[0] ||
        update_visible_contact(listener,4,51,6,origin,23.5)!=contact_rejected) return __LINE__;
    if(update_visible_contact(listener,0,0,0,origin,25.0)!=contact_unchanged ||
        update_visible_contact(listener,4,51,6,origin,24.5)!=contact_rejected ||
        update_visible_contact(listener,4,51,6,origin,26.0)!=contact_acquired) return __LINE__;
    listener[cue_life]++;
    reset_cue_life(listener);
    if(contact_matches(listener,4,51,6) || g_actor_contact[1][contact_observed_at]!=0.0 ||
        update_visible_contact(prior_observer,4,51,6,origin,27.0)!=contact_rejected ||
        update_visible_contact(listener,5,42,1,origin,27.0)!=contact_acquired ||
        update_visible_contact(prior_observer,0,0,0,origin,28.0)!=contact_rejected ||
        !contact_matches(listener,5,42,1) || !contact_matches(neighbor,9,92,3)) return __LINE__;
    retire_cue_owner(listener[cue_slot],listener[cue_userid]);
    listener[cue_userid]++;
    if(!set_cue_scope(listener) || contact_matches(listener,5,42,1) || !contact_matches(neighbor,9,92,3)) return __LINE__;

    new invalid[ActorCueScope]={33,15,1,2,1};
    if(set_cue_scope(invalid)) return __LINE__;
    invalid[cue_slot]=0;
    reset_cue_life(invalid);
    record_cue_second(invalid,cue_seen,0,321);
    if(recall_cue(invalid,cue_seen,321,321)!=-2 || idle_cue_sector(invalid,321,anchor)!=-1) return __LINE__;
    return 0;
}
