#include <float>
#include "reflexcore_lobby_view.inc"

// Each pair compares the shared calculation to that caller's previous expression.
main()
{
    new const Float:eye[3]={10.0,-20.0,5.0};
    new const Float:targets[][3]={
        {18.0,-20.0,5.0},{17.99,-20.0,5.0},{10.0,-20.0,42.0},{10.0,-20.0,5.0},
        {26.0,-4.0,20.0},{26.0,-36.0,-5.0},{-6.0,-4.0,80.0},{-6.0,-36.0,-80.0}
    };
    for(new n=0;n<sizeof(targets);n++){
        new Float:dx=targets[n][0]-eye[0],Float:dy=targets[n][1]-eye[1];
        new Float:horizontal=floatsqroot(dx*dx+dy*dy);
        new Float:actor_pitch=14.0,Float:actor_yaw=103.0;
        if(horizontal>=8.0){
            actor_yaw=floatatan2(dy,dx,degrees);
            actor_pitch=floatclamp(-floatatan2(targets[n][2]-eye[2],horizontal,degrees),-67.0,67.0);
        }
        new Float:pitch=14.0,Float:yaw=103.0;
        new bool:valid=lobby_target_view(eye,targets[n],pitch,yaw,true);
        if(valid!=(horizontal>=8.0) || _:pitch!=_:actor_pitch || _:yaw!=_:actor_yaw) return __LINE__;
        new Float:pilot_pitch=floatclamp(-floatatan2(targets[n][2]-eye[2],floatsqroot(dx*dx+dy*dy),degrees),-67.0,67.0);
        new Float:pilot_yaw=floatatan2(dy,dx,degrees);
        if(!lobby_target_view(eye,targets[n],pitch,yaw,false) || _:pitch!=_:pilot_pitch || _:yaw!=_:pilot_yaw) return __LINE__;
    }
    return 0;
}
