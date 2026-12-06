#include <float>

enum CsTeams { CS_TEAM_T=1, CS_TEAM_CT=2 };
#define pev_origin 1
#define PLAYER_COUNT 6
new g_userid[PLAYER_COUNT+1],g_player_life[PLAYER_COUNT+1];
new CsTeams:g_team[PLAYER_COUNT+1],bool:g_alive[PLAYER_COUNT+1];
new Float:g_origin[PLAYER_COUNT+1][3],bool:g_visible[3][PLAYER_COUNT+1];
new g_invalid_trace,g_trace_count,g_replace_during_trace,g_change_team_during_trace;

get_maxplayers() {return PLAYER_COUNT;}
get_user_userid(id) {return g_userid[id];}
copy_point(Float:target[3],const Float:point[3]) {
    for(new axis=0;axis<3;axis++) target[axis]=point[axis];
}
pev(id,field,Float:point[3]) {
    if(field!=pev_origin) g_invalid_trace++;
    copy_point(point,g_origin[id]);
}
Float:get_distance_f(const Float:a[3],const Float:b[3]) {
    new Float:distance;
    for(new axis=0;axis<3;axis++){
        new Float:diff=a[axis]-b[axis];
        distance+=diff*diff;
    }
    return floatsqroot(distance);
}
Float:angle_delta(Float:value,Float:current) {
    new Float:delta=value-current;
    while(delta>180.0) delta-=360.0;
    while(delta< -180.0) delta+=360.0;
    return delta;
}
bool:known_enemy(id,CsTeams:team,observer) {
    return id>=1 && id<=PLAYER_COUNT && id!=observer && g_alive[id] && g_team[id]!=team;
}
bool:visible_body(id,const Float:eye[3],Float:point[3],trace,observer) {
    if(observer<1 || observer>2 || trace!=observer+10 || eye[0]!=g_origin[observer][0]){
        g_invalid_trace++;
        return false;
    }
    g_trace_count++;
    if(id==g_replace_during_trace) g_userid[id]++;
    if(id==g_change_team_during_trace) g_team[id]=g_team[observer];
    copy_point(point,g_origin[id]);
    point[2]+=12.0;
    return g_visible[observer][id];
}

Float:fixture_abs(Float:value) {return value<0.0 ? 0.0-value : value;}
#define floatabs fixture_abs
#include "reflexcore_lobby_contact.inc"

contact_for(observer,Float:target[3],&bool:retained,bool:tracking,prior=0,userid=0,life=0) {
    return select_visible_contact(observer,g_team[observer],g_origin[observer],0.0,observer+10,
        target,retained,tracking,prior,userid,life);
}

bool:validate_for(observer,Float:target[3],userid,life,Float:seen,Float:now) {
    return revalidate_visible_contact(observer,g_team[observer],3,userid,life,g_origin[observer],
        target,observer+10,seen,now,0.15);
}

main()
{
    new Float:target[3]={5.0,10.0,15.0},bool:retained;
    for(new id=1;id<=PLAYER_COUNT;id++){
        g_team[id]=id==1 || id==2 || id==5 ? CS_TEAM_T : CS_TEAM_CT;
        g_alive[id]=id!=6;
        g_userid[id]=id+10;g_player_life[id]=2;
    }
    g_origin[2][0]=10.0;
    g_origin[3][0]=100.0;
    g_origin[4][0]=125.0;
    g_origin[5][0]=18.0;
    g_origin[6][0]=20.0;
    g_visible[1][5]=g_visible[2][5]=g_visible[1][6]=g_visible[2][6]=true;
    if(contact_for(1,target,retained,true)!=0 || retained || target[2]!=15.0) return __LINE__;
    g_visible[1][3]=g_visible[2][4]=true;
    if(contact_for(1,target,retained,true)!=3 || retained || target[0]!=100.0 || target[2]!=12.0) return __LINE__;
    if(contact_for(2,target,retained,false)!=4 || retained || target[0]!=125.0) return __LINE__;

    g_visible[1][4]=g_visible[2][3]=true;
    if(contact_for(1,target,retained,true,4,14,2)!=4 || !retained) return __LINE__;
    if(contact_for(2,target,retained,false,4,14,2)!=3 || retained) return __LINE__;
    g_visible[1][4]=false;
    if(contact_for(1,target,retained,true,4,14,2)!=3 || retained || target[0]!=100.0) return __LINE__;
    g_visible[1][3]=false;
    if(contact_for(1,target,retained,true,3,13,2)!=0 || retained || target[0]!=100.0) return __LINE__;

    g_visible[1][4]=g_visible[2][4]=true;
    g_visible[2][3]=false;
    g_origin[4][0]=-10.0;g_origin[4][1]=100.0;
    if(contact_for(1,target,retained,true,4,14,2)!=4 || !retained) return __LINE__;
    if(contact_for(2,target,retained,false)!=0 || retained) return __LINE__;
    g_player_life[4]++;
    if(contact_for(1,target,retained,true,4,14,2)!=0 || retained) return __LINE__;
    g_userid[4]++;
    if(contact_for(1,target,retained,true,4,14,3)!=0 || retained) return __LINE__;
    if(contact_for(1,target,retained,true,4,15,3)!=4 || !retained) return __LINE__;

    g_origin[3][0]=g_origin[4][0]=100.0;g_origin[4][1]=0.0;
    g_visible[1][3]=true;
    if(contact_for(1,target,retained,true)!=3 || contact_for(2,target,retained,false)!=4) return __LINE__;
    g_visible[1][4]=false;g_visible[2][4]=false;
    g_origin[2][0]=0.0;g_origin[3][0]=2048.0;g_visible[2][3]=true;
    if(contact_for(1,target,retained,true)!=3 || contact_for(2,target,retained,false)!=0) return __LINE__;
    g_origin[3][0]+=1.0;
    if(contact_for(1,target,retained,true)!=0 || contact_for(2,target,retained,false)!=0) return __LINE__;

    g_origin[3][0]=200.0;
    g_visible[1][3]=true;g_visible[2][3]=false;
    if(!validate_for(1,target,13,2,10.0,10.1) || target[0]!=200.0 || target[2]!=12.0) return __LINE__;
    if(validate_for(2,target,13,2,10.0,10.1) || target[0]!=200.0) return __LINE__;
    new traces=g_trace_count;
    if(validate_for(1,target,13,2,1.0,0.95) || validate_for(1,target,13,2,0.0,0.15) ||
        validate_for(1,target,13,2,0.0,0.16) || validate_for(1,target,14,2,10.0,10.1) ||
        validate_for(1,target,13,3,10.0,10.1) || validate_for(1,target,0,2,10.0,10.1) ||
        g_trace_count!=traces || target[0]!=200.0) return __LINE__;
    g_origin[3][0]=250.0;g_replace_during_trace=3;
    if(validate_for(1,target,13,2,10.0,10.1) || target[0]!=200.0 || g_userid[3]!=14) return __LINE__;
    if(contact_for(1,target,retained,true,3,14,2)!=0 || target[0]!=200.0 || g_userid[3]!=15) return __LINE__;
    g_replace_during_trace=0;
    g_change_team_during_trace=3;
    if(validate_for(1,target,15,2,10.0,10.0) || target[0]!=200.0 || g_team[3]!=CS_TEAM_T) return __LINE__;
    g_team[3]=CS_TEAM_CT;
    if(contact_for(1,target,retained,true,3,15,2)!=0 || target[0]!=200.0 || g_team[3]!=CS_TEAM_T) return __LINE__;
    g_change_team_during_trace=0;
    g_team[3]=CS_TEAM_CT;
    if(!validate_for(1,target,15,2,10.0,10.0) || target[0]!=250.0) return __LINE__;
    return g_invalid_trace ? __LINE__ : 0;
}
