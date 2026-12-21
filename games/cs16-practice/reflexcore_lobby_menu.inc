// Keep the H team menu and the J bot menu on the standard AMXX menu path.
// Existing item numbers are used by the local controls fixture.
public show_lobby(id)
{
    if (!local_player(id)) return PLUGIN_HANDLED;
    new title[120], occupied=get_playersnum(1);
    formatex(title,charsmax(title),"ReflexCore | Aim profile: %s^nSlots: %d/%d (%d free)",
        g_precision[g_reflex] ? "Precision" : "Normal",occupied,get_maxplayers(),get_maxplayers()-occupied);
    new menu = menu_create(title, "choose");
    menu_additem(menu,g_precision[g_reflex] ? "Aim profile: Normal" : "Aim profile: Normal (active)","12");
    menu_additem(menu,g_precision[g_reflex] ? "Aim profile: Precision (active)" : "Aim profile: Precision","13");
    menu_additem(menu,"Follow me","5");
    menu_additem(menu,"Play Objective","8");
    menu_additem(menu,"Hold / Cover","6");
    menu_additem(menu,"Spectate ReflexCore / stop watching","9");
    menu_additem(menu,"Play on my team","0");
    menu_additem(menu,"Play against me","1");
    menu_additem(menu,"Add T bot","14");
    menu_additem(menu,"Add CT bot","2");
    new label[72];
    practice_menu_label(label,charsmax(label));
    menu_additem(menu,label,g_practice_owner ? "16" : "15");
    menu_additem(menu,"Bot settings (J)","10");
    menu_additem(menu,"Restart round","4");
    menu_additem(menu,"Regroup","11");
    bind_practice_menu(id,menu);
    menu_display(id,menu);
    return PLUGIN_HANDLED;
}

public choose(id, menu, item)
{
    new info[8], access, callback, name[64];
    if(item<0 || !consume_practice_menu(id,menu) || !menu_item_getinfo(menu,item,access,info,charsmax(info),name,charsmax(name),callback) || !is_str_num(info)){
        menu_destroy(menu);
        return PLUGIN_HANDLED;
    }
    item=str_to_num(info);
    menu_destroy(menu);
    if (item>16 || !local_player(id)) return PLUGIN_HANDLED;
    if (item == 10) return bot_menu(id);
    if (item == 14) return add_t(id);
    if (item == 15 || item == 16) return set_aim_practice(id,item == 15);
    if (item == 2) return add_ct(id);
    if (item == 3) return clear_bots(id);
    if (item == 4) return restart_round(id);
    if (item == 9) {
        if (g_watch[id]) {
            release_watch_target(id);
            g_watch[id]=0;
            g_dev_spectator_port[id]=0;
            return PLUGIN_HANDLED;
        }
        if (!owned_reflex()) {
            client_print(id,print_chat,"[ReflexCore] Add a teammate before watching.");
            return PLUGIN_HANDLED;
        }
        if (cs_get_user_team(id)!=CS_TEAM_SPECTATOR) engclient_cmd(id,"jointeam","6");
        if (cs_get_user_team(id)==CS_TEAM_SPECTATOR) {
            g_watch[id]=g_reflex_userid;
            g_watch_life[id]=-1;
            update_watchers();
        } else client_print(id,print_chat,"[ReflexCore] Choose Spectator first, then open H again.");
        return PLUGIN_HANDLED;
    }
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    if (item == 8) {
        if (!owned_reflex() || !g_nav_count) {client_print(id,print_chat,"[ReflexCore] Waiting for the actor and map route.");return PLUGIN_HANDLED;}
        actor_order(g_reflex,"objective");
        client_print(id,print_chat,"[ReflexCore] Playing the current objective.");
        return PLUGIN_HANDLED;
    }
    if (item == 12 || item == 13) {
        actor_order(g_reflex,item == 13 ? "precision" : "normal");
        client_print(id,print_chat,"[ReflexCore] Aim profile: %s",g_precision[g_reflex] ? "Precision" : "Normal");
        return show_lobby(id);
    }
    new CsTeams:team = cs_get_user_team(id);
    if (team != CS_TEAM_T && team != CS_TEAM_CT) {
        client_print(id, print_chat, "[ReflexCore] Join T or CT first.");
        return PLUGIN_HANDLED;
    }
    if (get_gametime() < g_lastChange + 2.0) return PLUGIN_HANDLED;
    if (item == 5 || item == 6 || item == 11) {
        if (!owned_reflex() || cs_get_user_team(g_reflex) != team) {
            client_print(id, print_chat, "[ReflexCore] Put ReflexCore on your team first.");
            return PLUGIN_HANDLED;
        }
        g_leader_userid[g_reflex]=get_user_userid(id);
        actor_order(g_reflex,item==6 ? "hold" : (item==11 ? "regroup" : "follow"));
        client_print(id,print_chat,g_hold[g_reflex] ? "[ReflexCore] Holding position." : "[ReflexCore] Regrouping to your reachable position.");
        return PLUGIN_HANDLED;
    }
    if (item != 0 && item != 1) return PLUGIN_HANDLED;
    g_hold[g_reflex] = false;
    g_roam[g_reflex] = false;
    g_manual_follow[g_reflex] = false;
    reset_reflex_route(g_reflex);
    g_lastChange = get_gametime();
    new ally = _:team, enemy = 3 - ally;
    stop_aim_practice();
    new side=item==0 ? ally : enemy;
    if(owned_reflex()){
        g_leader_userid[g_reflex]=get_user_userid(id);
        if(_:cs_get_user_team(g_reflex)!=side){
            reset_actor_life(g_reflex);
            cs_set_user_team(g_reflex,CsTeams:side);
            ExecuteHamB(Ham_CS_RoundRespawn,g_reflex);
        }
    }else if (!join_reflex(side, get_user_userid(id))) {
        client_print(id, print_chat, "[ReflexCore] Could not join the selected team.");
        return PLUGIN_HANDLED;
    }
    if(owned_reflex() && _:cs_get_user_team(g_reflex)==side) server_print("Lobby menu verified Reflex side %d",side);
    if (item == 0) ensure_opponent(enemy);
    return PLUGIN_HANDLED;
}

public bot_menu(id) {
    if (!lobby_operator(id)) return PLUGIN_HANDLED;
    new title[110],occupied=get_playersnum(1),label[72];
    formatex(title,charsmax(title),"Reflex practice  |  %d/%d slots^nH: Team controls",occupied,get_maxplayers());
    new menu=menu_create(title,"bot_choice");
    practice_menu_label(label,charsmax(label));
    menu_additem(menu,label,g_practice_owner ? "stop" : "start");
    menu_additem(menu,g_practice_auto_fire ? "Practice fire: Automatic" : "Practice fire: Manual","trigger");
    menu_additem(menu,"Request one eligible shot","shot");
    menu_additem(menu,g_practice_fast_turn ? "Quick turn: On" : "Quick turn: Off","turn");
    menu_additem(menu,g_hop_actor ? "Teammate bunny hop: On" : "Teammate bunny hop: Off","hop");
    menu_additem(menu,"Add T bot","t");
    menu_additem(menu,"Add CT bot","ct");
    menu_additem(menu,"Remove all bots","clear");
    menu_additem(menu,"Easy opponents","easy");
    menu_additem(menu,"Normal opponents","medium");
    menu_additem(menu,"Hard opponents","hard");

    bind_practice_menu(id,menu);
    menu_display(id,menu);
    return PLUGIN_HANDLED;
}

public bot_choice(id,menu,item) {
    new command[12],access,callback;
    if(item>=0 && consume_practice_menu(id,menu))
        menu_item_getinfo(menu,item,access,command,charsmax(command),_,_,callback);
    menu_destroy(menu);
    if(!command[0] || !lobby_operator(id)) return PLUGIN_HANDLED;
    if(equal(command,"start") || equal(command,"stop")) return set_aim_practice(id,equal(command,"start")!=0,true);
    if(equal(command,"trigger")) return change_practice_control(id,2);
    if(equal(command,"shot")) return change_practice_control(id,3);
    if(equal(command,"turn")) return change_practice_control(id,4);
    if(equal(command,"hop")) return toggle_actor_hop(id);
    if(equal(command,"t")) return add_t(id);
    if(equal(command,"ct")) return add_ct(id);
    if(equal(command,"clear")) return clear_bots(id);
    if(!equal(command,"easy") && !equal(command,"medium") && !equal(command,"hard")) return PLUGIN_HANDLED;
    new difficulty=equal(command,"easy") ? 0 : (equal(command,"medium") ? 2 : 4);
    set_cvar_num("yb_difficulty",difficulty);
    client_print(id,print_chat,"[ReflexCore] New bot difficulty: %d. Existing players retained.",difficulty);
    return bot_menu(id);
}
