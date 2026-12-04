// Round-local observations. Each cell stores the most recent eight-way
// bearing in that second, or -1 for an event with no known direction.
enum { cue_seen, cue_shot, cue_step, cue_damage, cue_ally, cue_drop, cue_plant, cue_count };
#define HISTORY_SECONDS 300
#define IDLE_CUE_SECONDS 4
new g_history[cue_count][HISTORY_SECONDS+1], g_cues[cue_count];
new g_history_round, g_history_userid, g_history_team;
new g_glance_kind=-1, g_glance_second;

set_cue_scope(round_id,userid,team)
{
    if(g_history_round==round_id && g_history_userid==userid && g_history_team==team) return;
    for(new kind=0;kind<cue_count;kind++){
        arrayset(g_history[kind],0,HISTORY_SECONDS+1);
        g_cues[kind]=0;
    }
    g_history_round=round_id;
    g_history_userid=userid;
    g_history_team=team;
    g_glance_kind=-1;
}

reset_cue_life(round_id,userid,team)
{
    set_cue_scope(round_id,userid,team);
    g_glance_kind=-1;
}

record_cue_second(kind,sector,second)
{
    if(!g_history_userid || (g_history_team!=1 && g_history_team!=2) ||
       kind<0 || kind>=cue_count || sector < -1 || sector>7 || second<0) return;
    new slot=second%(HISTORY_SECONDS+1);
    if((g_history[kind][slot]>>4)!=second+1) g_cues[kind]++;
    g_history[kind][slot]=((second+1)<<4)|(sector+1);
    if(sector>=0 && (kind==cue_seen || kind==cue_shot || kind==cue_step)){
        g_glance_kind=kind;
        g_glance_second=second;
    }
}

// -2 means absent/expired. -1 is an observation without a bearing.
recall_cue(kind,second,now)
{
    if(kind<0 || kind>=cue_count || second<0 || second>now || now-second>HISTORY_SECONDS) return -2;
    new entry=g_history[kind][second%(HISTORY_SECONDS+1)];
    return (entry>>4)==second+1 ? (entry&15)-1 : -2;
}

idle_cue_sector(now)
{
    if(g_glance_kind<0 || now<g_glance_second || now-g_glance_second>IDLE_CUE_SECONDS) return -1;
    return recall_cue(g_glance_kind,g_glance_second,now);
}
