// Owned server-only short-horizon approach traces. There is no model dispatch here.
#define LEARN_HORIZON 8000
#define LEARN_OFF 0
#define LEARN_OBSERVE 1
#define LEARN_ADAPT 2
#if defined RC_V2_POLICY_FIXTURE
new g_lr_eval_controller[65];
#endif

new g_lr_map[65], g_lr_session[33], g_lr_behavior[65], g_lr_baseline[65], g_lr_cost_id[65];
new g_lr_seq;
new g_lr_round, g_lr_life, g_lr_actor, g_lr_team, g_lr_goal, g_lr_primary, g_lr_alternate;
new bool:g_lr_in_flight;
new g_lr_travel, g_lr_alternate_travel;
new g_lr_mode;
new g_lr_request[33];
new Float:g_lr_last_read;

// Approach v2 is a separate observational stream. Its results are not v1 labels.
#define LEARN_V2_LOG "addons/reflex-lobby/learning/approaches-v2.tsv"

enum {
    lr_admitted, lr_finished, lr_direct, lr_reached, lr_contact, lr_horizon,
    lr_replanned, lr_goal_changed, lr_life_ended, lr_mode_disabled,
    lr_ineligible, lr_no_route, lr_no_alternative, lr_cooldown, lr_invalid, lr_io_error, lr_count
};
new g_lr_counts[lr_count], g_lr_routes[65], g_lr_memory_rejected;

stock bool:learning_hash(const value[], len) {
    if (strlen(value) != len) return false;
    for (new i; i < len; i++) {
        if ((value[i] < '0' || value[i] > '9') && (value[i] < 'a' || value[i] > 'f')) return false;
    }
    return true;
}

stock bool:learning_read_line(const path[], value[], max_len) {
    new file = fopen(path, "rt");
    if (!file) return false;
    fgets(file, value, max_len);
    fclose(file);
    trim(value);
    return value[0] != 0;
}

stock learning_mode() {
#if defined REFLEXCORE_OWNER_BOTS_BUILD
    if(!lobby_is_local()) return LEARN_OFF;
#endif
    new Float:now = get_gametime();
    if (now >= g_lr_last_read) {
        g_lr_last_read = now + 0.75;
        new setting[12];
        g_lr_mode = LEARN_OFF;
        g_lr_request[0] = 0;
        if (learning_read_line("addons/reflex-lobby/learning/mode.txt", setting, charsmax(setting))) {
            if (equal(setting, "observe")) g_lr_mode = LEARN_OBSERVE;
            else if (equal(setting, "learn")) g_lr_mode = LEARN_ADAPT;
            else if (!equal(setting, "off")) return g_lr_mode;

            // The actor witnesses the bytes it actually used, including repeated Off requests.
            new stamp[80], session[34], request[34], expected[12];
            if (g_lr_map[0] && learning_read_line("addons/reflex-lobby/learning/mode-request.txt", stamp, charsmax(stamp)) &&
                parse(stamp,session,charsmax(session),request,charsmax(request),expected,charsmax(expected)) == 3 &&
                equal(session, g_lr_session) && learning_hash(request, 32) && equal(expected, setting))
                copy(g_lr_request, charsmax(g_lr_request), request);
        }
    }
    return g_lr_mode;
}

stock learning_set_behavior(const hash[]) {
    if (learning_hash(hash, 64)) copy(g_lr_behavior, charsmax(g_lr_behavior), hash);
}

stock learning_setup() {
    // The launcher rotates this identity for every owned server. Player status
    // can still report its session when collection prerequisites are unavailable.
    if (!learning_read_line("addons/reflex-lobby/learning-session.txt", g_lr_session, charsmax(g_lr_session)) ||
        !learning_hash(g_lr_session, 32)) {
        g_lr_session[0] = 0;
        return;
    }
    if (!learning_read_line("addons/reflex-lobby/learning-map.txt", g_lr_map, charsmax(g_lr_map)) ||
        !learning_hash(g_lr_map, 64) ||
        !learning_read_line("addons/reflex-lobby/learning-behavior.txt", g_lr_baseline, charsmax(g_lr_baseline)) ||
        !learning_hash(g_lr_baseline, 64)) {
        g_lr_map[0] = 0;
        return;
    }
    learning_set_behavior(g_lr_baseline);
#if defined RC_V2_POLICY_FIXTURE
    learning_read_line("addons/reflex-lobby/learning-controller.txt",g_lr_eval_controller,charsmax(g_lr_eval_controller));
#endif
    if (!learning_read_line("addons/reflex-lobby/learning-routes.txt", g_lr_routes, charsmax(g_lr_routes)) ||
        !learning_hash(g_lr_routes, 64)) g_lr_routes[0] = 0;
    new ignored[65];
    g_lr_memory_rejected = learning_read_line("addons/reflex-lobby/learning/experience-active.txt", ignored, charsmax(ignored)) ? 1 : 0;
}

stock learning_count(reason) {
    if (g_lr_counts[reason] < 1000000) g_lr_counts[reason]++;
}

stock learning_begin_v2(round, life, userid, team, goal, primary, alternate, travel, alternate_travel) {
    if (learning_mode() == LEARN_OFF) return false;
    if (!g_lr_map[0] || !g_lr_behavior[0] || !g_lr_routes[0] || round < 1 || life < 1 ||
        userid < 1 || userid > 65535 || (team != 1 && team != 2) ||
        goal < 1 || goal > 2 || primary < 0 || primary > 256 || alternate < -1 ||
        alternate > 256 || alternate == primary || travel < 0 || alternate_travel < -1 ||
        ((alternate == -1) != (alternate_travel == -1)) || g_lr_in_flight || g_lr_seq >= 50000) {
        learning_count(lr_invalid);
        return false;
    }
    g_lr_round=round; g_lr_life=life; g_lr_actor=userid;
    g_lr_team=team; g_lr_goal=goal; g_lr_primary=primary; g_lr_alternate=alternate;
    g_lr_travel=travel; g_lr_alternate_travel=alternate_travel;
    g_lr_in_flight=true;
    g_lr_seq++;
    learning_count(lr_admitted);
    if (!primary) learning_count(lr_direct);
    if (alternate == -1) learning_count(lr_no_alternative);
    if (get_cvar_num("mp_logdetail") & 3)
        log_message("RC_APPROACH_START %s %d %d %d %d", g_lr_session, round, life, userid, g_lr_seq);
    return true;
}

stock learning_end_v2(reason, elapsed, progress, stall, damage_in, damage_out) {
    if (!g_lr_in_flight) return;
    g_lr_in_flight=false;
    learning_count(reason);
    if (reason == lr_mode_disabled) return;
    if (elapsed < 1 || elapsed > LEARN_HORIZON || progress < 0 || progress > 10000 ||
        stall < 0 || stall > elapsed || damage_in < 0 || damage_out < 0) {
        learning_count(lr_invalid);
        return;
    }
    if (file_size(LEARN_V2_LOG) > 8388096) { learning_count(lr_io_error); return; }
    new log=fopen(LEARN_V2_LOG,"at");
    if (!log) { learning_count(lr_io_error); return; }
    new written=fprintf(log,"rc_approach_v2 %s %s %s %s %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d^n",
        g_lr_map,g_lr_routes,g_lr_behavior,g_lr_session,g_lr_round,g_lr_life,g_lr_actor,g_lr_seq,
        g_lr_team,g_lr_goal,g_lr_primary,g_lr_alternate,g_lr_travel,g_lr_alternate_travel,
        reason,elapsed,progress,stall,damage_in,damage_out);
    // Keep outgoing health loss distinct from contact and from engine-log corroboration.
    if(written > 0) {
        log_message("RC_APPROACH_END %s %d %d %d %d reason=%d damage_out=%d",g_lr_session,
            g_lr_round,g_lr_life,g_lr_actor,g_lr_seq,reason,damage_out);
        learning_count(lr_finished);
    } else learning_count(lr_io_error);
    fclose(log);
}
