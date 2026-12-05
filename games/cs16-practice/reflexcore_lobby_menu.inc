// ShowMenu owns numeric input. Stock CS 1.6 menu text has a fixed palette,
// so the four RGB themes draw the same keys on the local player's HUD.
new const TEAM_MENU_TITLE[]="ReflexCore team controls";
new const TEAM_THEMES[][]={"Pink","Violet","Gradient","Glitter","Classic"};
new const TEAM_ACTIONS[]={12,13,5,8,6,9,0,1,14,2,15,4,11,17};
new const TEAM_LABELS[][]={"Normal aim","Precision aim","Follow me","Play objective",
    "Hold / Cover","Watch Reflex / stop watching","Play on my team","Play against me",
    "Add T bot","Add CT bot","Start aim practice","Restart round","Regroup","Menu style"};
new g_team_menu_id, g_team_hud, g_team_shadow;
new g_team_menu_theme[33], g_team_menu_page[33], bool:g_team_menu_open[33];

register_team_menu() {
    g_team_menu_id=register_menuid(TEAM_MENU_TITLE);
    register_menucmd(g_team_menu_id,1023,"team_menu_key");
    g_team_hud=CreateHudSyncObj();
    g_team_shadow=CreateHudSyncObj();
}

team_menu_text(id,text[],size) {
    new page=g_team_menu_page[id],occupied=get_playersnum(1);
    new len=formatex(text,size,"REFLEXCORE   |   %s aim^n%d/%d slots (%d free)   |   J Practice^n^n",
        g_precision ? "Precision" : "Normal",occupied,get_maxplayers(),get_maxplayers()-occupied);
    for (new k=0;k<7;k++) {
        new index=page*7+k,action=TEAM_ACTIONS[index],label[66];
        if (action==17) formatex(label,charsmax(label),"Menu style: %s",TEAM_THEMES[g_team_menu_theme[id]]);
        else if (action==15) practice_menu_label(label,charsmax(label));
        else formatex(label,charsmax(label),"%s%s",TEAM_LABELS[index],
            (action==12 && !g_precision) || (action==13 && g_precision) ? "  [active]" : "");
        len+=formatex(text[len],size-len,"%d   %s^n",k+1,label);
    }
    formatex(text[len],size-len,"^n%s     0   Close",page ? "8   Back" : "9   More");
}

open_team_menu(id,page) {
    new keys=127|MENU_KEY_0|(page ? MENU_KEY_8 : MENU_KEY_9);
    g_team_menu_page[id]=page;
    g_team_menu_open[id]=true;
    if (g_team_menu_theme[id]==4) {
        new text[480];team_menu_text(id,text,charsmax(text));
        show_menu(id,keys,text,-1,TEAM_MENU_TITLE);
    } else {
        show_menu(id,keys," ",-1,TEAM_MENU_TITLE);
        draw_team_hud(id);
    }
}

draw_team_hud(id) {
    new text[480],r=255,g=116,b=202,style=g_team_menu_theme[id];
    if (style==4) return;
    if (style==1) {r=207;g=162;b=255;}
    else if (style==2 || style==3) {
        new Float:mix=(floatsin(get_gametime()*1.7,radian)+1.0)*0.5;
        r-=floatround(55.0*mix); g+=floatround(40.0*mix); b+=floatround(50.0*mix);
        if (style==3 && (floatround(get_gametime()*2.0,floatround_floor)%4)==0) {
            r=255;g=208;b=243;
        }
    }
    team_menu_text(id,text,charsmax(text));
    set_hudmessage(28,16,36,0.037,0.173,0,0.0,0.8,0.0,0.0);
    ShowSyncHudMsg(id,g_team_shadow,"%s",text);
    set_hudmessage(r,g,b,0.035,0.17,0,0.0,0.8,0.0,0.0);
    ShowSyncHudMsg(id,g_team_hud,"%s",text);
}

close_team_hud(id) {
    g_team_menu_open[id]=false;
    ClearSyncHud(id,g_team_hud);
    ClearSyncHud(id,g_team_shadow);
}

refresh_team_hud(id) {
    if (!g_team_menu_open[id] || !is_user_connected(id)) return;
    new menu,keys;get_user_menu(id,menu,keys);
    if (menu!=g_team_menu_id) close_team_hud(id);
    else draw_team_hud(id);
}

public team_menu_key(id,key) {
    if (!g_team_menu_open[id] || !local_player(id)) return PLUGIN_HANDLED;
    new page=g_team_menu_page[id];
    close_team_hud(id);
    if (key==7 || key==8) open_team_menu(id,key==8);
    else if (key>=0 && key<7) {
        new action=TEAM_ACTIONS[page*7+key];
        if (action==17) {
            g_team_menu_theme[id]=(g_team_menu_theme[id]+1)%sizeof(TEAM_THEMES);
            open_team_menu(id,page);
        }
        else return team_action(id,action==15 && g_practice_owner ? 16 : action);
    }
    return PLUGIN_HANDLED;
}
