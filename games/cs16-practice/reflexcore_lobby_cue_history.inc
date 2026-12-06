// Round-local observations. Each cell stores the most recent eight-way
// bearing in that second, or -1 for an event with no known direction.
enum { cue_seen, cue_shot, cue_step, cue_damage, cue_ally, cue_drop, cue_plant, cue_count };
enum ActorCueScope {
    cue_slot,
    cue_userid,
    cue_life,
    cue_round,
    cue_team
};
#define HISTORY_SECONDS 300
#define IDLE_CUE_SECONDS 4
new g_cue_scope[PLAYER_LIMIT+1][ActorCueScope];
new g_history[PLAYER_LIMIT+1][cue_count][HISTORY_SECONDS+1];
new g_cues[PLAYER_LIMIT+1][cue_count];
new g_glance_kind[PLAYER_LIMIT+1], g_glance_second[PLAYER_LIMIT+1];
new Float:g_glance_eye[PLAYER_LIMIT+1][3];

bool:valid_cue_scope(const scope[ActorCueScope])
{
    return scope[cue_slot]>0 && scope[cue_slot]<=PLAYER_LIMIT && scope[cue_userid]>0
        && scope[cue_round]>=0 && scope[cue_life]>=0 && (scope[cue_team]==1 || scope[cue_team]==2);
}

bool:cue_scope_matches(const scope[ActorCueScope])
{
    if(!valid_cue_scope(scope)) return false;
    new slot=scope[cue_slot];
    return g_cue_scope[slot][cue_userid]==scope[cue_userid] &&
        g_cue_scope[slot][cue_life]==scope[cue_life] && g_cue_scope[slot][cue_round]==scope[cue_round]
        && g_cue_scope[slot][cue_team]==scope[cue_team];
}

// Only an engine-verified current actor can bind a scope. Writes, reads and
// delayed observations must match that exact binding.
bool:set_cue_scope(const scope[ActorCueScope])
{
    if(!valid_cue_scope(scope)) return false;
    if(cue_scope_matches(scope)) return true;
    new slot=scope[cue_slot];
    new bool:same_owner=g_cue_scope[slot][cue_userid]==scope[cue_userid];
    if(same_owner && (scope[cue_life]<g_cue_scope[slot][cue_life] ||
        scope[cue_round]<g_cue_scope[slot][cue_round])) return false;
    if(!same_owner || g_cue_scope[slot][cue_round]!=scope[cue_round] || g_cue_scope[slot][cue_team]!=scope[cue_team]){
        for(new kind=0;kind<cue_count;kind++){
            arrayset(g_history[slot][kind],0,HISTORY_SECONDS+1);
            g_cues[slot][kind]=0;
        }
    }
    for(new ActorCueScope:field=cue_slot;field<ActorCueScope;field++) g_cue_scope[slot][field]=scope[field];
    g_glance_kind[slot]=-1;
    return true;
}

reset_cue_life(const scope[ActorCueScope])
{
    if(set_cue_scope(scope)) g_glance_kind[scope[cue_slot]]=-1;
}

retire_cue_owner(slot,userid)
{
    if(slot>0 && slot<=PLAYER_LIMIT && g_cue_scope[slot][cue_userid]==userid){
        g_cue_scope[slot][cue_userid]=0;
        g_glance_kind[slot]=-1;
    }
}

record_cue_second(const scope[ActorCueScope],kind,sector,second,const Float:eye[3]={0.0,0.0,0.0})
{
    if(!cue_scope_matches(scope) || kind<0 || kind>=cue_count ||
        sector < -1 || sector>7 || second<0) return;
    new actor=scope[cue_slot], index=second%(HISTORY_SECONDS+1);
    if((g_history[actor][kind][index]>>4)!=second+1) g_cues[actor][kind]++;
    g_history[actor][kind][index]=((second+1)<<4)|(sector+1);
    if(sector>=0 && (kind==cue_seen || kind==cue_shot || kind==cue_step)){
        g_glance_kind[actor]=kind;
        g_glance_second[actor]=second;
        for(new axis=0;axis<3;axis++) g_glance_eye[actor][axis]=eye[axis];
    }
}

cue_seconds(const scope[ActorCueScope],kind)
{
    return cue_scope_matches(scope) && kind>=0 && kind<cue_count ? g_cues[scope[cue_slot]][kind] : 0;
}

// -2 means absent/expired. -1 is an observation without a bearing.
recall_cue(const scope[ActorCueScope],kind,second,now)
{
    if(!cue_scope_matches(scope) || kind<0 || kind>=cue_count ||
        second<0 || second>now || now-second>HISTORY_SECONDS) return -2;
    new entry=g_history[scope[cue_slot]][kind][second%(HISTORY_SECONDS+1)];
    return (entry>>4)==second+1 ? (entry&15)-1 : -2;
}

idle_cue_sector(const scope[ActorCueScope],now,Float:eye[3])
{
    if(!cue_scope_matches(scope)) return -1;
    new slot=scope[cue_slot], kind=g_glance_kind[slot], second=g_glance_second[slot];
    if(kind<0 || now<second || now-second>IDLE_CUE_SECONDS) return -1;
    new sector=recall_cue(scope,kind,second,now);
    if(sector>=0){
        for(new axis=0;axis<3;axis++) eye[axis]=g_glance_eye[slot][axis];
    }
    return sector;
}
