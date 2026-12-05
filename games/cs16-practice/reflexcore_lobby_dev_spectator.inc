// Owned loopback spectator launch. One ticket, one GoldSrc client.
new g_dev_spectator_port[33], g_dev_spectator_tries[33];

dev_spectator_ticket(id)
{
    if(!is_dedicated_server() || !get_cvar_num("rc_lobby_studio") ||
        !local_player(id) || !spectator_client(id)) return 0;
    new bind[32], address[32], token[40], expected[40], line[88], path[]="addons/reflex-lobby/dev-spectator.txt";
    get_cvar_string("ip",bind,charsmax(bind));
    if(!equal(bind,"127.0.0.1")) return 0;
    get_user_ip(id,address,charsmax(address),0);
    if(!equal(address,"127.0.0.1:",10)) return 0;
    get_user_info(id,"_rcdev",token,charsmax(token));
    if(strlen(token)!=32 || file_size(path)<44 || file_size(path)>=sizeof(line)) return 0;
    new file=fopen(path,"rt");
    if(!file) return 0;
    fgets(file,line,charsmax(line)); fclose(file);
    new endpoint[32];
    if(parse(line,expected,charsmax(expected),endpoint,charsmax(endpoint))!=2 ||
        !equal(token,expected) || !equal(address,endpoint) || !delete_file(path)) return 0;
    return str_to_num(address[10]);
}

public dev_spectator_join(data[],task)
{
    new id=task-13000;
    if(!g_dev_spectator_port[id] || !local_player(id) || get_user_userid(id)!=data[0] || !spectator_client(id)) return;
    if(cs_get_user_team(id)==CS_TEAM_SPECTATOR) return;
    if(cs_get_user_team(id)!=CS_TEAM_UNASSIGNED || g_dev_spectator_tries[id]++>=6){
        g_dev_spectator_port[id]=0;
        return;
    }
    engclient_cmd(id,"jointeam","6");
    set_task(0.75,"dev_spectator_join",task,data,1);
}

write_dev_spectator(status)
{
    if(!owned_reflex() || !is_user_alive(g_reflex)) return;
    for(new id=1; id<=get_maxplayers(); id++){
        if(g_dev_spectator_port[id] && local_player(id) && cs_get_user_team(id)==CS_TEAM_SPECTATOR &&
            pev(id,pev_iuser1)==OBS_IN_EYE && pev(id,pev_iuser2)==g_reflex && g_watch[id]==g_reflex_userid){
            fprintf(status,"dev_spectator_port=%d^n",g_dev_spectator_port[id]);
            return;
        }
    }
}
