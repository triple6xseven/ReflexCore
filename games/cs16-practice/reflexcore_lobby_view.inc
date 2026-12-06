// Project a target supplied by the caller into the engine's view angles.
stock bool:lobby_target_view(const Float:eye[3],const Float:target[3],
    &Float:pitch,&Float:yaw,bool:keep_close_view)
{
    new Float:dx=target[0]-eye[0],Float:dy=target[1]-eye[1];
    new Float:horizontal=floatsqroot(dx*dx+dy*dy);
    if(keep_close_view && !(horizontal>=8.0)) return false;
    pitch=floatclamp(-floatatan2(target[2]-eye[2],horizontal,degrees),-67.0,67.0);
    yaw=floatatan2(dy,dx,degrees);
    return true;
}
