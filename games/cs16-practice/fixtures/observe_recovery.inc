// Independent observer for the development fixture. Only the initial pose is provisioned.
#include "practice_placement.inc"
const RD_LIMIT=16;
new Float:rd_spawn[RD_LIMIT][3], rd_site[RD_LIMIT], rd_arm[RD_LIMIT];
new rd_index, bool:rd_started, bool:rd_placed;
new Float:rd_at;

bool:recovery_approaching(actor)
{
    return equal(g_goal[actor],"objective") && equal(g_reason[actor],"approach_site") &&
        !g_actor_contact[actor][contact_target];
}

public recovery_practice()
{
    if(!lobby_is_local() || get_playersnum()!=0 || rd_started ||
        !learning_hash(g_lr_session,32)) return PLUGIN_HANDLED;
    new file=fopen("addons/reflex-lobby/practice-starts.txt","rt");
    if(!file) return PLUGIN_HANDLED;
    new line[96],site[4],x[22],y[22],z[22],arm[4],count;
    while(count<RD_LIMIT && fgets(file,line,charsmax(line))){
        if(parse(line,site,charsmax(site),x,charsmax(x),y,charsmax(y),z,charsmax(z),arm,charsmax(arm))!=5 ||
            !(equal(site,"0") || equal(site,"1")) || !(equal(arm,"0") || equal(arm,"1"))) break;
        rd_site[count]=str_to_num(site);
        rd_spawn[count][0]=str_to_float(x);
        rd_spawn[count][1]=str_to_float(y);
        rd_spawn[count][2]=str_to_float(z);
        rd_arm[count++]=str_to_num(arm);
    }
    fclose(file);
    if(count!=RD_LIMIT || !join_reflex(_:CS_TEAM_T,0)) return PLUGIN_HANDLED;
    practice_userid=g_reflex_userid;
    practice_serial=g_reflex_serial;
    rd_started=true;
    server_cmd("yb add 2 0 2 1 Practice-CT");
    recovery_round();
    set_task(0.1,"recovery_observer",13420,"",0,"b");
    return PLUGIN_HANDLED;
}

recovery_round()
{
    if(practice_owner()) g_hold[g_reflex]=true;
    g_rd_stage=0;
    g_rd_recoveries=0;
    rd_placed=false;
    rd_at=get_gametime();
    server_cmd("sv_restart 1");
}

public recovery_observer()
{
    if(!practice_owner()){
        g_rd_stage=0;
        remove_task(13420);
        return;
    }
    new Float:now=get_gametime(),Float:point[3];
    if(!rd_placed && !g_frozen && now-rd_at>=2.4 && owned_reflex() && is_user_alive(g_reflex)){
        if(!practice_place(rd_spawn[rd_index],rd_site[rd_index])){
            // The engine may have applied a partial pose change. Never replay it.
            remove_task(13420);
            return;
        }
        rd_placed=true;
        rd_at=now;
        g_rd_trial=rd_index+1;
        g_rd_arm=rd_arm[rd_index];
        g_rd_stage=1;
        g_rd_round=g_round;
        g_rd_life=g_player_life[g_reflex];
        g_rd_userid=g_reflex_userid;
        log_message("RC_RD_OPEN %s %d %d %d %d %d",g_lr_session,g_rd_trial,
            g_rd_round,g_rd_life,g_rd_userid,g_rd_arm);
    }

    new outcome;
    if(rd_placed && g_rd_stage>=2){
        if(!recovery_bound(g_reflex) || g_rd_stage==3 || !recovery_approaching(g_reflex)) outcome=2;
        else{
            pev(g_reflex,pev_origin,point);
            new ms=max(0,floatround((now-g_rd_at)*1000.0));
            log_message("RC_RD_POSE %s %d %d %d %d %d %.3f %.3f %.3f",g_lr_session,
                g_rd_trial,g_rd_round,g_rd_life,g_rd_userid,ms,point[0],point[1],point[2]);
            if(g_rd_dispatched && nav_at(point,g_rd_target,26.0)) outcome=3;
            else if(ms>=2200) outcome=4;
        }
    }
    if(!outcome && now-rd_at>=(rd_placed ? 10.0 : 7.0)){
        if(!rd_placed) outcome=5;
        else if(g_rd_stage==1) outcome=1;
        else outcome=2;
    }
    if(!outcome) return;
    log_message("RC_RD_END %s %d %d %d",g_lr_session,rd_index+1,outcome,g_rd_recoveries);
    if(++rd_index>=RD_LIMIT){
        g_rd_stage=0;
        if(practice_owner()) g_hold[g_reflex]=true;
        log_message("RC_RD_COMPLETE %s %d",g_lr_session,rd_index);
        remove_task(13420);
    }else recovery_round();
}
