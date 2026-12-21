// Practice fixtures pin the joined actor before they change its pose.
new practice_userid, practice_serial;

bool:practice_owner()
{
    return owned_reflex() && g_reflex_userid==practice_userid &&
        g_reflex_serial==practice_serial && lobby_is_local();
}

bool:practice_place(const Float:spawn[3],site)
{
    if(!practice_owner() || g_frozen || !is_user_alive(g_reflex)) return false;
    new actor=g_reflex, life=g_player_life[actor], round=g_round, Float:point[3];
    copy_point(point,spawn);
    point[2]+=4.0;
    engfunc(EngFunc_SetOrigin,actor,point);
    engfunc(EngFunc_DropToFloor,actor);
    if(!practice_owner() || actor!=g_reflex || g_frozen || round!=g_round ||
        life!=g_player_life[actor] || !is_user_alive(actor)) return false;
    actor_order(actor,"objective");
    return practice_owner() && actor==g_reflex && !g_frozen && round==g_round &&
        life==g_player_life[actor] && set_site_objective(actor,practice_userid,life,site);
}
