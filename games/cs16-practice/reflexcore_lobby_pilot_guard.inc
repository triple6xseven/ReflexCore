// The same interval bounds refresh and the lifetime of a previous contact.
#define PILOT_REFRESH_SECONDS 0.15

pilot_cached_buttons(id,Float:now)
{
    if(!(g_pilot_buttons&IN_ATTACK)) return g_pilot_buttons;
    new Float:eye[3],Float:point[3];
    if(g_pilot_contact){
        new trace=create_tr2();
        eye_position(id,eye);
        new bool:visible=revalidate_visible_contact(id,g_pilot_team,g_pilot_contact,g_pilot_contact_userid,
            g_pilot_contact_life,eye,point,trace,g_pilot_contact_at,now,PILOT_REFRESH_SECONDS);
        free_tr2(trace);
        if(!visible){
            g_pilot_buttons&=~IN_ATTACK;
            return g_pilot_buttons;
        }
    }

    // Both shots and C4 use IN_ATTACK. A cached intent belongs to the weapon
    // that produced it. A combat command also uses the position just traced.
    new clip,reserve,weapon=get_user_weapon(id,clip,reserve);
    if(weapon!=g_pilot_attack_weapon || (g_pilot_contact && clip<=0)) g_pilot_buttons&=~IN_ATTACK;
    else if(g_pilot_contact) lobby_target_view(eye,point,g_pilot_angles[0],g_pilot_angles[1],false);
    return g_pilot_buttons;
}
