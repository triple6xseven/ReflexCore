// Owned server-only short-horizon approach traces. There is no model dispatch here.
#define LEARN_DIR "addons/reflex-lobby/learning"
#define LEARN_LOG "addons/reflex-lobby/learning/approaches.tsv"
#define LEARN_HORIZON 8000
#define LEARN_FEATURES 5
#define LEARN_CAP 24
#define LEARN_LINE 512
#define LEARN_OFF 0
#define LEARN_OBSERVE 1
#define LEARN_ADAPT 2

new g_lr_map[65], g_lr_session[33], g_lr_behavior[65], g_lr_baseline[65], g_lr_cost_id[65];
new g_lr_rows[LEARN_CAP][4], g_lr_used, g_lr_seq;
new g_lr_round, g_lr_life, g_lr_actor, g_lr_team, g_lr_goal, g_lr_primary, g_lr_alternate, g_lr_choice;
new bool:g_lr_in_flight;
new g_lr_features[2][LEARN_FEATURES];
new g_lr_mode;
new Float:g_lr_last_read;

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
    new Float:now = get_gametime();
    if (now >= g_lr_last_read) {
        g_lr_last_read = now + 0.75;
        new setting[12];
        g_lr_mode = LEARN_OFF;
        if (learning_read_line("addons/reflex-lobby/learning/mode.txt", setting, charsmax(setting))) {
            if (equal(setting, "observe")) g_lr_mode = LEARN_OBSERVE;
            else if (equal(setting, "learn")) g_lr_mode = LEARN_ADAPT;
        }
    }
    return g_lr_mode;
}

stock learning_set_behavior(const hash[]) {
    if (learning_hash(hash, 64)) copy(g_lr_behavior, charsmax(g_lr_behavior), hash);
}

stock bool:learning_load_costs(const path[], const expected[]) {
    new file = fopen(path, "rt");
    if (!file) return false;
    new line[LEARN_LINE], schema[25], map[65], sha[65], base[65], policy[65];
    fgets(file, line, charsmax(line));
    if (parse(line, schema, charsmax(schema), map, charsmax(map), sha, charsmax(sha), base, charsmax(base), policy, charsmax(policy)) != 5 ||
        !equal(schema, "rc_approach_cost_v1") || !equal(map, g_lr_map) || !equal(base, g_lr_baseline) || !learning_hash(sha, 64) || !learning_hash(policy, 64) ||
        (expected[0] && !equal(expected, sha))) {
        fclose(file);
        return false;
    }
    new incoming[LEARN_CAP][4], used;
    while (!feof(file)) {
        line[0] = 0;
        fgets(file, line, charsmax(line));
        trim(line);
        if (!line[0]) continue;
        new team_s[8], goal_s[8], option_s[8], cost_s[8], count_s[8];
        if (used == LEARN_CAP ||
            parse(line, team_s, charsmax(team_s), goal_s, charsmax(goal_s), option_s, charsmax(option_s),
                cost_s, charsmax(cost_s), count_s, charsmax(count_s)) != 5 ||
            !is_str_num(team_s) || !is_str_num(goal_s) || !is_str_num(option_s) ||
            !is_str_num(cost_s) || !is_str_num(count_s)) {
            fclose(file);
            return false;
        }
        new team = str_to_num(team_s), goal = str_to_num(goal_s), option = str_to_num(option_s);
        new cost = str_to_num(cost_s), count = str_to_num(count_s);
        if ((team != 1 && team != 2) || goal < 1 || goal > 8 || option < 1 || option > 65535 ||
            cost < 0 || cost > 4500 || count < 1 || count > 24) {
            fclose(file);
            return false;
        }
        for (new i; i < used; i++) {
            if (incoming[i][0] == team && incoming[i][1] == goal && incoming[i][2] == option) {
                fclose(file);
                return false;
            }
        }
        incoming[used][0] = team;
        incoming[used][1] = goal;
        incoming[used][2] = option;
        incoming[used++][3] = cost;
    }
    fclose(file);
    if (!used) return false;
    for (new i; i < used; i++) for (new j; j < 4; j++) g_lr_rows[i][j] = incoming[i][j];
    g_lr_used = used;
    copy(g_lr_cost_id, charsmax(g_lr_cost_id), sha);
    learning_set_behavior(policy);
    return true;
}

stock learning_setup() {
    if (!learning_read_line("addons/reflex-lobby/learning-map.txt", g_lr_map, charsmax(g_lr_map)) ||
        !learning_hash(g_lr_map, 64) ||
        !learning_read_line("addons/reflex-lobby/learning-session.txt", g_lr_session, charsmax(g_lr_session)) ||
        !learning_hash(g_lr_session, 32) ||
        !learning_read_line("addons/reflex-lobby/learning-behavior.txt", g_lr_baseline, charsmax(g_lr_baseline)) ||
        !learning_hash(g_lr_baseline, 64)) {
        g_lr_map[0] = 0;
        return;
    }
    new remembered[65], path[192];
    learning_set_behavior(g_lr_baseline);
    if (learning_read_line("addons/reflex-lobby/learning/experience-active.txt", remembered, charsmax(remembered)) &&
        learning_hash(remembered, 64)) {
        formatex(path, charsmax(path), "%s/experience-%s.txt", LEARN_DIR, remembered);
        learning_load_costs(path, remembered);
    }
}

stock learning_round() {
    if (!g_lr_map[0] || learning_mode() != LEARN_ADAPT) return;
    new queued[65], path[192];
    if (!learning_read_line("addons/reflex-lobby/learning/experience-next.txt", queued, charsmax(queued)) ||
        !learning_hash(queued, 64) || equal(queued, g_lr_cost_id)) return;
    formatex(path, charsmax(path), "%s/experience-%s.txt", LEARN_DIR, queued);
    if (learning_load_costs(path, queued)) {
        new file = fopen("addons/reflex-lobby/learning/experience-active.txt", "wt");
        if (file) {
            fprintf(file, "%s^n", queued);
            fclose(file);
        }
        server_print("Reflex approach experience applied at round boundary %s", queued);
    }
}

stock learning_penalty(team, goal, option) {
    for (new i; i < g_lr_used; i++) {
        if (g_lr_rows[i][0] == team && g_lr_rows[i][1] == goal && g_lr_rows[i][2] == option)
            return g_lr_rows[i][3];
    }
    return 0;
}

stock learning_cancel() { g_lr_in_flight = false; }

stock bool:learning_begin(round, life, userid, team, goal, primary, alternate, choice,
    const first[LEARN_FEATURES], const other[LEARN_FEATURES]) {
    if (!g_lr_map[0] || !g_lr_behavior[0] || learning_mode() == LEARN_OFF || round < 1 || life < 1 ||
        userid < 1 || userid > 65535 || (team != 1 && team != 2) || goal < 1 || goal > 8 ||
        primary < 1 || primary > 65535 || alternate < 0 || alternate > 65535 || alternate == primary ||
        (choice != primary && (!alternate || choice != alternate))) return false;
    for (new i; i < LEARN_FEATURES; i++) {
        if (first[i] < 0 || first[i] > 10000 || other[i] < 0 || other[i] > 10000 || (!alternate && other[i]))
            return false;
    }
    if (g_lr_in_flight || g_lr_seq >= 50000) return false;
    g_lr_round = round;
    g_lr_life = life;
    g_lr_actor = userid;
    g_lr_team = team;
    g_lr_goal = goal;
    g_lr_primary = primary;
    g_lr_alternate = alternate;
    g_lr_choice = choice;
    for (new i; i < LEARN_FEATURES; i++) {
        g_lr_features[0][i] = first[i];
        g_lr_features[1][i] = other[i];
    }
    g_lr_in_flight = true;
    g_lr_seq++;
    return true;
}

stock learning_end(round, life, userid, elapsed, progress, stall, damage, bool:reached, bool:engaged) {
    if (!g_lr_in_flight) return;
    g_lr_in_flight = false;
    g_lr_last_read = 0.0;
    if (learning_mode() == LEARN_OFF || round != g_lr_round || life != g_lr_life || userid != g_lr_actor ||
        elapsed < 1 || elapsed > LEARN_HORIZON || progress < 0 || progress > 10000 || stall < 0 ||
        stall > elapsed || damage < 0 || damage > 200 || (reached && progress < 8000) ||
        file_size(LEARN_LOG) > 8388096) return;
    new log = fopen(LEARN_LOG, "at");
    if (!log) return;
    fprintf(log, "rc_approach_v1 %s %s %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %d %s %d %d %d %d %d %d^n",
        g_lr_map, g_lr_session, round, life, userid, g_lr_seq, g_lr_team, g_lr_goal, g_lr_choice,
        g_lr_primary, g_lr_features[0][0], g_lr_features[0][1], g_lr_features[0][2], g_lr_features[0][3], g_lr_features[0][4],
        g_lr_alternate, g_lr_features[1][0], g_lr_features[1][1], g_lr_features[1][2], g_lr_features[1][3], g_lr_features[1][4],
        g_lr_behavior, elapsed, progress, stall, damage, _:reached, _:engaged);
    fclose(log);
}
