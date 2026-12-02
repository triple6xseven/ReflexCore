// This scorer is compiled only into isolated evaluation modules with a checked export.
#if defined RC_V2_POLICY_FIXTURE
#include "reflexcore_v2_export.inc"
new g_lr_eval_arm = -1;

Float:learning_v2_neural(travel,team,site)
{
    new Float:distance=float(clamp(travel,0,4096))/4096.0;
    new Float:value=V2_OFFSET;
    for(new i=0;i<sizeof(v2_input);i++){
        new Float:x=v2_bias[i]+v2_input[i][0]*distance+
            v2_input[i][1]*float(team-1)+v2_input[i][2]*float(site-1);
        // Bounded tanh equivalent. Pawn has no native float tanh.
        new Float:e=floatpower(2.718281828,2.0*x);
        value+=v2_output[i]*(e-1.0)/(e+1.0);
    }
    return value;
}

learning_v2_penalty(team,site,option)
{
    for(new i=0;i<V2_EXPERIENCE_COUNT;i++){
        if(v2_experience[i][0]==team && v2_experience[i][1]==site &&
           v2_experience[i][2]==option) return v2_experience[i][3];
    }
    return 0;
}

bool:learning_v2_select(team,site,primary,alternate,travel,alternate_travel)
{
    if(g_lr_eval_arm<0 || g_lr_eval_arm>2 || !equal(g_lr_map,V2_MAP) ||
       !equal(g_lr_routes,V2_ROUTES) || !equal(g_lr_eval_controller,V2_CONTROLLER) ||
       !equal(g_lr_session,V2_SESSION)) return false;
    new Float:b1=float(travel)+float(learning_v2_penalty(team,site,primary))*0.0256;
    new Float:b2=float(alternate_travel)+float(learning_v2_penalty(team,site,alternate))*0.0256;
    new c=primary, b=b2<b1 ? alternate : primary;
    new Float:c1=b1, Float:c2=b2;
    if(g_lr_eval_arm==2){
        c1-=floatclamp(learning_v2_neural(travel,team,site),-1.0,1.0)*64.0;
        c2-=floatclamp(learning_v2_neural(alternate_travel,team,site),-1.0,1.0)*64.0;
        c=c2<c1 ? alternate : primary;
    }
    new selected=g_lr_eval_arm==2 ? c : (g_lr_eval_arm==1 ? b : primary);
    log_message("RC_V2_DECISION %s %d %d %d %d %d %d %d %d %d %.5f %.5f %.5f %.5f %s",
        g_lr_session,g_round,g_player_life[g_reflex],g_lr_seq+1,g_lr_eval_arm,primary,alternate,
        travel,alternate_travel,selected,b1,b2,c1,c2,V2_CANDIDATE);
    return selected==alternate;
}
#endif
