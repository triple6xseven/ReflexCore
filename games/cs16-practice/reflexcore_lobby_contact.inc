bool:contact_is_current(observer,CsTeams:team,id,userid,life)
{
    return userid>0 && life>=0 && known_enemy(id,team,observer) &&
        get_user_userid(id)==userid && g_player_life[id]==life;
}

// Choose a current visible opponent from the caller's own eye and view.
// Only the teammate passes a contact to retain. A lost contact never returns
// an opponent or publishes a new position from a failed trace.
select_visible_contact(observer,CsTeams:team,const Float:eye[3],Float:view_yaw,trace,
    Float:target[3],&bool:retained,bool:track_contact,previous=0,previous_userid=0,previous_life=0)
{
    new selected,selected_userid,selected_life,Float:point[3],Float:selected_point[3],bool:selected_previous;
    // Keep the existing teammate-inclusive and F9-exclusive range boundaries.
    new Float:best=track_contact ? 2049.0 : 2048.0;
    retained=false;
    for(new id=1;id<=get_maxplayers();id++){
        if(!known_enemy(id,team,observer)) continue;
        new userid=get_user_userid(id),life=g_player_life[id];
        if(userid<=0 || life<0) continue;
        pev(id,pev_origin,point);
        new Float:distance=get_distance_f(eye,point);
        if(distance>2048.0) continue;
        new bool:seen_before=track_contact && id==previous && userid==previous_userid && life==previous_life;
        new Float:score=distance*(seen_before ? 0.60 : 1.0);
        if(!(score<best)) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,view_yaw))>(seen_before ? 105.0 : 80.0) ||
           !visible_body(id,eye,point,trace,observer)) continue;
        if(!contact_is_current(observer,team,id,userid,life)) continue;
        best=score;
        selected=id;
        selected_previous=seen_before;
        selected_userid=userid;
        selected_life=life;
        copy_point(selected_point,point);
    }
    // A later trace may have changed the winner's slot. Publish only its original identity.
    if(!selected || !contact_is_current(observer,team,selected,selected_userid,selected_life)) return 0;
    retained=selected_previous;
    copy_point(target,selected_point);
    return selected;
}

bool:revalidate_visible_contact(observer,CsTeams:team,id,userid,life,const Float:eye[3],
    Float:target[3],trace,Float:observed_at,Float:now,Float:max_age)
{
    new Float:age=now-observed_at;
    if(!(age>=0.0 && age<max_age) || !contact_is_current(observer,team,id,userid,life)) return false;
    new Float:point[3];
    if(!visible_body(id,eye,point,trace,observer) || !contact_is_current(observer,team,id,userid,life)) return false;
    copy_point(target,point);
    return true;
}
