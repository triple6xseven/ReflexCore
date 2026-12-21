// The same interval bounds refresh and the lifetime of a previous contact.
#define PILOT_REFRESH_SECONDS 0.15

pilot_contact_button(weapon,clip,reserve)
{
    if(weapon<=0 || weapon>CSW_LAST_WEAPON || !(CSW_ALL_GUNS & (1<<weapon))) return 0;
    if(clip>0) return IN_ATTACK;
    return (clip==0 && reserve>0) ? IN_RELOAD : 0;
}

bool:pilot_plant_zone(id)
{
    return g_pilot_team==CS_TEAM_T && (cs_get_user_mapzones(id)&CS_MAPZONE_BOMBTARGET)!=0;
}

pilot_cached_buttons(id,Float:now)
{
    if(!(g_pilot_buttons&(IN_ATTACK|IN_RELOAD))) return g_pilot_buttons;
    new Float:eye[3],Float:point[3];
    if(g_pilot_contact && (g_pilot_buttons&IN_ATTACK)){
        new trace=create_tr2();
        eye_position(id,eye);
        new bool:visible=revalidate_visible_contact(id,g_pilot_team,g_pilot_contact,g_pilot_contact_userid,
            g_pilot_contact_life,eye,point,trace,g_pilot_contact_at,now,PILOT_REFRESH_SECONDS);
        free_tr2(trace);
        if(!visible) g_pilot_buttons&=~IN_ATTACK;
    }

    // Re-read after the trace. A cached command can lose buttons, never gain one.
    new clip,reserve,weapon=get_user_weapon(id,clip,reserve),allowed;
    if(weapon==g_pilot_command_weapon){
        if(g_pilot_contact) allowed=pilot_contact_button(weapon,clip,reserve);
        else if(weapon==CSW_C4 && pilot_plant_zone(id)) allowed=IN_ATTACK;
    }
    g_pilot_buttons&=~(IN_ATTACK|IN_RELOAD)|allowed;
    if(g_pilot_contact && (g_pilot_buttons&IN_ATTACK))
        lobby_target_view(eye,point,g_pilot_angles[0],g_pilot_angles[1],false);
    return g_pilot_buttons;
}
