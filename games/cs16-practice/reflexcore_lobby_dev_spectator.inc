// The Studio worker requests the camera after verifying its Sandboxie socket.
new g_dev_spectator_port[33], g_dev_spectator_tries[33];

accept_dev_spectator()
{
    if(!is_dedicated_server() || !get_cvar_num("rc_lobby_studio") || !g_lr_session[0]) return;
    new lan[32], session[33], endpoint[32], address[32], line[88], path[]="addons/reflex-lobby/dev-spectator.txt";
    get_cvar_string("rc_lobby_host",lan,charsmax(lan));
    if(lan[0] || file_size(path)<44 || file_size(path)>=sizeof(line)) return;
    new file=fopen(path,"rt");
    if(!file) return;
    fgets(file,line,charsmax(line)); fclose(file);
    if(!delete_file(path) || parse(line,session,charsmax(session),endpoint,charsmax(endpoint))!=2 ||
        !equal(session,g_lr_session) || !equal(endpoint,"127.0.0.1:",10)) return;
    for(new id=1; id<=get_maxplayers(); id++){
        if(!local_player(id) || !spectator_client(id)) continue;
        get_user_ip(id,address,charsmax(address),0);
        if(!equal(address,endpoint)) continue;
        if(g_dev_spectator_port[id]) return;
        g_dev_spectator_port[id]=str_to_num(endpoint[10]);
        g_dev_spectator_tries[id]=0;
        new data[1]; data[0]=get_user_userid(id);
        dev_spectator_join(data,13000+id);
        return;
    }
}

public dev_spectator_join(data[],task)
{
    new id=task-13000;
    if(!g_dev_spectator_port[id] || !local_player(id) || get_user_userid(id)!=data[0] || !spectator_client(id)) return;
    if(cs_get_user_team(id)==CS_TEAM_SPECTATOR) return;
    if(cs_get_user_team(id)!=CS_TEAM_UNASSIGNED || g_dev_spectator_tries[id]++>=20){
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
