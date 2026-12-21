// Included only in the disposable campaign build. No fixture commands ship in the lobby.
#define PRACTICE_LIMIT 24

new Float:practice_start[PRACTICE_LIMIT][3];
new practice_site[PRACTICE_LIMIT], practice_count, practice_trial;
new Float:practice_at;
new bool:practice_placed;
new practice_userid, practice_serial;

public approach_practice()
{
    if(!lobby_is_local() || get_playersnum()!=0 || practice_count) return PLUGIN_HANDLED;
    new name[32]; get_mapname(name,charsmax(name));
    if(!equal(name,"de_dust2") || learning_mode()==LEARN_OFF) return PLUGIN_HANDLED;
    new file=fopen("addons/reflex-lobby/practice-starts.txt","rt");
    if(!file) return PLUGIN_HANDLED;
    new line[96],site[4],x[22],y[22],z[22];
    while(practice_count<PRACTICE_LIMIT && fgets(file,line,charsmax(line))){
        if(parse(line,site,charsmax(site),x,charsmax(x),y,charsmax(y),z,charsmax(z))!=4 ||
            !(equal(site,"0") || equal(site,"1"))) break;
        practice_site[practice_count]=str_to_num(site);
        practice_start[practice_count][0]=str_to_float(x);
        practice_start[practice_count][1]=str_to_float(y);
        practice_start[practice_count][2]=str_to_float(z);
        practice_count++;
    }
    fclose(file);
    if(practice_count!=PRACTICE_LIMIT || !join_reflex(_:CS_TEAM_T,0)) return PLUGIN_HANDLED;
    practice_userid=g_reflex_userid;
    practice_serial=g_reflex_serial;
    server_cmd("yb add 2 0 2 1 Practice-CT");
    practice_next_round();
    set_task(0.1,"approach_practice_tick",13420,"",0,"b");
    return PLUGIN_HANDLED;
}

practice_next_round()
{
    if(owned_reflex()) g_hold[g_reflex]=true;
    practice_at=get_gametime();
    practice_placed=false;
    server_cmd("sv_restart 1");
}

public approach_practice_tick()
{
    if(!owned_reflex() || g_reflex_userid!=practice_userid || g_reflex_serial!=practice_serial ||
        !lobby_is_local() || learning_mode()==LEARN_OFF){
        remove_task(13420);
        return;
    }
    new Float:now=get_gametime();
    if(!practice_placed && !g_frozen && now-practice_at>=2.4 && is_user_alive(g_reflex)){
        new Float:origin[3];
        copy_point(origin,practice_start[practice_trial]);
        origin[2]+=4.0;
        engfunc(EngFunc_SetOrigin,g_reflex,origin);
        engfunc(EngFunc_DropToFloor,g_reflex);
        actor_order(g_reflex,"objective");
        set_site_objective(g_reflex,g_reflex_userid,g_player_life[g_reflex],practice_site[practice_trial]);
        practice_placed=true;
        practice_at=now;
        log_message("RC_PRACTICE_START %d %d %d",practice_trial+1,g_round,g_player_life[g_reflex]);
    }
    new Float:limit=practice_placed ? 9.0 : 7.0;
    if(now-practice_at<limit) return;
    if(g_lr_in_flight) cancel_approach(lr_goal_changed);
    log_message("RC_PRACTICE_TERMINAL %d placed=%d",practice_trial+1,_:practice_placed);
    if(++practice_trial>=practice_count){
        if(owned_reflex()) g_hold[g_reflex]=true;
        log_message("RC_PRACTICE_COMPLETE %d",practice_trial);
        remove_task(13420);
    }else practice_next_round();
}
