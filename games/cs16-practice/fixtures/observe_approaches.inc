// Included only in the disposable campaign build. No fixture commands ship in the lobby.
#if defined RC_V2_POLICY_FIXTURE
#define PRACTICE_LIMIT 36
new practice_arm[PRACTICE_LIMIT];
#else
#define PRACTICE_LIMIT 24
#endif

new Float:practice_start[PRACTICE_LIMIT][3];
new practice_site[PRACTICE_LIMIT], practice_count, practice_trial;
new Float:practice_at;
new bool:practice_placed;

public approach_practice()
{
    if(!lobby_is_local() || get_playersnum()!=0 || practice_count) return PLUGIN_HANDLED;
    new name[32]; get_mapname(name,charsmax(name));
    if(!equal(name,"de_dust2") || learning_mode()==LEARN_OFF) return PLUGIN_HANDLED;
    new file=fopen("addons/reflex-lobby/practice-starts.txt","rt");
    if(!file) return PLUGIN_HANDLED;
    new line[96],site[4],x[22],y[22],z[22];
    while(practice_count<PRACTICE_LIMIT && fgets(file,line,charsmax(line))){
#if defined RC_V2_POLICY_FIXTURE
        new arm[4];
        if(parse(line,site,charsmax(site),x,charsmax(x),y,charsmax(y),z,charsmax(z),arm,charsmax(arm))!=5 ||
            !(equal(arm,"0") || equal(arm,"1") || equal(arm,"2"))) break;
        practice_arm[practice_count]=str_to_num(arm);
#else
        if(parse(line,site,charsmax(site),x,charsmax(x),y,charsmax(y),z,charsmax(z))!=4) break;
#endif
        if(!(equal(site,"0") || equal(site,"1"))) break;
        practice_site[practice_count]=str_to_num(site);
        practice_start[practice_count][0]=str_to_float(x);
        practice_start[practice_count][1]=str_to_float(y);
        practice_start[practice_count][2]=str_to_float(z);
        practice_count++;
    }
    fclose(file);
    if(practice_count!=PRACTICE_LIMIT || !join_reflex(_:CS_TEAM_T,0)) return PLUGIN_HANDLED;
    server_cmd("yb add 2 0 2 1 Practice-CT");
    practice_next_round();
    set_task(0.1,"approach_practice_tick",13420,"",0,"b");
    return PLUGIN_HANDLED;
}

practice_next_round()
{
    g_hold=true;
    g_lr_explore=false;
#if defined RC_V2_POLICY_FIXTURE
    g_lr_eval_arm=-1;
#endif
    practice_at=get_gametime();
    practice_placed=false;
    server_cmd("sv_restart 1");
}

public approach_practice_tick()
{
    new Float:now=get_gametime();
    if(!practice_placed && !g_frozen && now-practice_at>=2.4 && owned_reflex() && is_user_alive(g_reflex)){
        new Float:origin[3];
        copy_point(origin,practice_start[practice_trial]);
        origin[2]+=4.0;
        engfunc(EngFunc_SetOrigin,g_reflex,origin);
        engfunc(EngFunc_DropToFloor,g_reflex);
        actor_order("objective");
        g_site_choice=practice_site[practice_trial];
#if defined RC_V2_POLICY_FIXTURE
        g_lr_eval_arm=practice_arm[practice_trial];
        log_message("RC_V2_ARM %s %d %d %d %d %s",g_lr_session,practice_trial+1,g_lr_eval_arm,
            g_round,g_player_life[g_reflex],V2_CANDIDATE);
#else
        g_lr_explore=(practice_trial % 2)==1;
#endif
        practice_placed=true;
        practice_at=now;
        log_message("RC_PRACTICE_START %d %d %d",practice_trial+1,g_round,g_player_life[g_reflex]);
    }
    new Float:limit=practice_placed ? 9.0 : 7.0;
    if(now-practice_at<limit) return;
    g_lr_explore=false;
    if(g_lr_in_flight) cancel_approach(lr_goal_changed);
    log_message("RC_PRACTICE_TERMINAL %d placed=%d",practice_trial+1,_:practice_placed);
    if(++practice_trial>=practice_count){
        g_hold=true;
        log_message("RC_PRACTICE_COMPLETE %d",practice_trial);
        remove_task(13420);
    }else practice_next_round();
}
