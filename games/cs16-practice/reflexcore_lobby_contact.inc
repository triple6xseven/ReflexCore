// Choose a current visible opponent from the caller's own eye and view.
// Only the teammate passes a contact to retain. A lost contact never returns
// an opponent or publishes a new position from a failed trace.
select_visible_contact(observer,CsTeams:team,const Float:eye[3],Float:view_yaw,trace,
    Float:target[3],&bool:retained,bool:track_contact,previous=0,previous_userid=0,previous_life=0)
{
    new selected,Float:point[3];
    // Keep the existing teammate-inclusive and F9-exclusive range boundaries.
    new Float:best=track_contact ? 2049.0 : 2048.0;
    retained=false;
    for(new id=1;id<=get_maxplayers();id++){
        if(!known_enemy(id,team,observer)) continue;
        pev(id,pev_origin,point);
        new Float:distance=get_distance_f(eye,point);
        if(distance>2048.0) continue;
        new bool:seen_before=track_contact && id==previous &&
            get_user_userid(id)==previous_userid && g_player_life[id]==previous_life;
        new Float:score=distance*(seen_before ? 0.60 : 1.0);
        if(!(score<best)) continue;
        new Float:yaw=floatatan2(point[1]-eye[1],point[0]-eye[0],degrees);
        if(floatabs(angle_delta(yaw,view_yaw))>(seen_before ? 105.0 : 80.0) ||
           !visible_body(id,eye,point,trace,observer)) continue;
        best=score;
        selected=id;
        retained=seen_before;
        copy_point(target,point);
    }
    return selected;
}
