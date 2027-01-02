// Check trusted local studies read-only. An interrupted return or a comparison
// of separately demonstrated settings requires an explicit expectation.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

function digest(kind, body) {
    const hash = createHash('sha256');
    for (const part of [`reflexcore.replay.${kind}.v1`, body]) {
        const size = Buffer.alloc(8);
        size.writeBigUInt64LE(BigInt(Buffer.byteLength(part)));
        hash.update(size).update(part);
    }
    return hash.digest('hex');
}

function check(path, original, stoppedFind = false) {
    const db = new DatabaseSync(join(path, 'experience.sqlite3'), { readOnly: true });
    const all = sql => db.prepare(sql).all();
    const single = table => {
        const rows = all(`SELECT * FROM ${table}`);
        assert.equal(rows.length, 1);
        return rows[0];
    };
    try {
        db.exec('PRAGMA trusted_schema = OFF; PRAGMA query_only = ON');
        assert.equal(all('PRAGMA integrity_check')[0].integrity_check, 'ok');
        assert.equal(all('PRAGMA foreign_key_check').length, 0);
        const policy = single('run_policy');
        const capsule = single('capsules');
        const kit = single('compatibility');
        const rule = JSON.parse(capsule.content);
        const steps = all('SELECT * FROM decisions ORDER BY generation');
        const examples = all('SELECT * FROM examples');
        assert.equal(kit.digest, digest('compatibility', kit.record));
        assert.equal(policy.compatibility, kit.digest);
        const contract = JSON.parse(kit.record);
        assert.equal(contract.profile, 'owned_windows_search_v1');
        assert.equal(contract.action, 'set_one_filter_on_v1');
        assert.equal(contract.evidence, 'scoped_candidates_v1');
        assert.equal(contract.features, 'one_pending_filter_v1');
        assert.equal(contract.verifier, 'fixture_search_counts_v1');
        assert.equal(capsule.digest, digest('capsule', capsule.content));
        assert.equal(rule.schema, 'reflexcore.replay.search-on.v1');
        assert.equal(rule.compatibility, kit.digest);
        assert.ok(Number.isSafeInteger(rule.revision) && rule.revision > 0);
        assert.ok(policy.session && policy.run);
        if (stoppedFind) {
            assert.ok(original && policy.source === 'recall_windows');
            assert.equal(all('SELECT * FROM completion').length, 0);
        } else {
            const proof = single('completion');
            assert.equal(proof.session, policy.session);
            assert.equal(proof.capsule, capsule.digest);
            assert.equal(proof.target, steps[original ? 0 : 3].effect);
            assert.equal(proof.retention, steps.at(-2).effect);
            assert.equal(proof.final_effect, steps.at(-1).effect);
        }
        assert.equal(all('SELECT * FROM preview_registry').length, original ? 0 : 1);
        assert.equal(policy.admit_preview, original ? 0 : 1);
        assert.ok([0, 1].includes(policy.collect_samples));
        assert.equal(examples.length, 2 * policy.collect_samples);
        assert.ok(rule.goal === 1 || rule.goal === 2);
        const native = policy.source === 'recall_windows';
        if (original) {
            assert.notEqual(policy.session, original.session);
            assert.notEqual(policy.run, original.run);
            assert.equal(capsule.digest, original.id);
            assert.ok(native || policy.source === 'recall');
            assert.equal(policy.collect_samples, 0);
        } else {
            assert.equal(policy.source, 'replay_hook');
            assert.equal(rule.lesson, steps[0].effect);
            assert.equal(rule.source, steps[2].effect);
            const archive = readFileSync(join(path, 'apps', 'presets', 'replay-apps-v1.bin'));
            assert.equal(single('lesson_store').sha256, createHash('sha256').update(archive).digest('hex'));
        }

        const controls = ['Stop', 'Stale', 'Revert'];
        const route = original
            ? ['ReopenTarget', ...(native ? ['NativeFind'] : []), 'ReopenSource', 'TargetCheck']
            : ['Demonstrate', 'Teach', 'Source', 'Adapt', ...controls, ...controls, 'Retain', 'TargetCheck'];
        const apps = original ? ['Wpf', ...(native ? ['WindowsFind'] : []), 'Forms', 'Wpf']
            : ['Forms', 'Forms', 'Forms', 'Wpf', 'Forms', 'Forms', 'Forms', 'Wpf', 'Wpf', 'Wpf', 'Forms', 'Wpf'];
        const outcomes = { Demonstrate: 'learned', Teach: 'learned', Stop: 'interrupted', Stale: 'stale', Revert: 'conflict' };
        assert.equal(steps.length, stoppedFind ? 2 : route.length);
        const seen = new Set();
        const results = [];
        const observations = [];
        let last = -1;
        for (const [i, row] of steps.entries()) {
            const b = JSON.parse(row.before_json);
            const s = b.scope;
            const key = digest('scope', JSON.stringify(s));
            assert.equal(row.generation, i + 1);
            assert.equal(s.generation, row.generation);
            assert.equal(s.phase, route[i]);
            assert.equal(s.app, apps[i]);
            assert.equal(s.capsule, original || i >= 3 ? capsule.digest : null);
            assert.equal(s.run, policy.run);
            assert.equal(s.session, policy.session);
            assert.equal(s.compatibility, kit.digest);
            assert.equal(b.offer.scope, key);
            assert.equal(b.before.scope, key);
            assert.ok(last < b.before.tick && b.before.tick <= b.issued);
            assert.ok(b.issued - b.before.tick < 1_500_000);
            assert.equal(row.selection, digest('selection', row.before_json));
            const observation = digest('read', JSON.stringify(b.before));
            assert.deepEqual(b.offer.options, [1, 2]);
            const ids = b.offer.options.map(id => digest('option', JSON.stringify([observation, id])));
            for (const id of [key, observation, ...ids]) {
                assert.ok(!seen.has(id));
                seen.add(id);
            }
            const goal = s.phase === 'Teach' ? 3 - rule.goal : rule.goal;
            assert.equal(s.goal, s.phase === 'Demonstrate' ? 0 : goal);
            assert.equal(b.offer.selected, s.goal);
            assert.equal(s.revision, row.disposition === 'learned' ? 0 : rule.revision);
            assert.equal(b.offer.revision, s.revision);
            const selected = b.offer.selected === 0 ? null : ids[goal - 1];
            const candidates = { observation, ids, selected };
            assert.deepEqual(b.candidates, candidates);
            const counts = JSON.parse(readFileSync(join(path, 'apps', key + '.json'), 'utf8').replace(/^\uFEFF/, ''));
            if (stoppedFind && i === 1) {
                assert.equal(row.disposition, 'unknown');
                assert.equal(row.effect, null);
                assert.equal(row.after_json, null);
                assert.equal(s.collect, false);
                assert.equal(b.observation, null);
                const initial = { searches: 1, caseOn: 0, wordsOn: 0, matches: 7, count: 8,
                    caseChanges: 0, wordsChanges: 0, first: -1, last: -1,
                    hasDuplicate: 0, duplicateOn: 0, duplicateChanges: 0 };
                assert.deepEqual(b.before.state, initial);
                assert.deepEqual(counts, { ...initial, caseChanges: Number(goal === 1), wordsChanges: Number(goal === 2) });
                continue;
            }
            const a = JSON.parse(row.after_json);
            assert.equal(row.disposition, outcomes[s.phase] ?? 'verified');
            assert.deepEqual(s, a.scope);
            assert.equal(a.after.scope, key);
            assert.equal(b.before.environment, a.after.environment);
            assert.ok(b.issued < a.after.tick && a.after.tick - b.issued <= 30_000_000);
            last = a.after.tick;
            assert.equal(a.selection, row.selection);
            assert.equal(row.effect, digest('effect', row.after_json));
            assert.equal(a.disposition, row.disposition);
            assert.equal(a.selected, goal);
            assert.equal(a.revision === rule.revision, s.phase !== 'Teach');
            const witness = digest('read', JSON.stringify(a.after));
            assert.ok(!seen.has(witness));
            seen.add(witness);
            assert.deepEqual(a.provenance, { run: s.run, session: s.session, generation: i + 1, candidates, witness });
            // Focus can change after the read. The visible range and corpus cannot.
            delete counts.deactivations;
            assert.deepEqual(counts, a.after.state);
            const start = b.before.state;
            const size = { Adapt: 88, Retain: 64, TargetCheck: 72, ReopenTarget: 96,
                NativeFind: 8, ReopenSource: 56 }[s.phase] ?? 80;
            assert.equal(start.count, size);
            assert.equal(counts.count, size);
            assert.equal(counts.first, start.first);
            assert.equal(counts.last, start.last);
            if (s.phase === 'NativeFind') {
                assert.deepEqual([start.first, start.last], [-1, -1]);
            } else {
                assert.ok(Number.isInteger(start.first) && Number.isInteger(start.last) &&
                    0 <= start.first && start.first <= start.last && start.last < size);
            }
            const changes = s.phase === 'Stale' ? 0 : s.phase === 'Revert' ? 2 : 1;
            for (const [prefix, option] of [['case', 1], ['words', 2], ['duplicate', 0]]) {
                assert.equal(start[prefix + 'Changes'], 0);
                assert.equal(start[prefix + 'On'], 0);
                assert.equal(counts[prefix + 'Changes'], option === goal ? changes : 0);
                assert.equal(counts[prefix + 'On'], Number(option === goal && changes === 1));
            }
            assert.equal(start.hasDuplicate, 0);
            assert.equal(counts.hasDuplicate, Number(s.phase === 'Stale'));
            assert.equal(start.searches, s.phase === 'NativeFind' ? 1 : undefined);
            assert.equal(counts.searches, s.phase === 'NativeFind' ? 2 : undefined);
            if (row.disposition !== 'verified') {
                assert.equal(start.matches, 70);
                assert.equal(counts.matches, changes === 1 ? (goal === 1 ? 30 : 40) : 70);
            }
            if (row.disposition === 'verified') {
                results.push([s.phase, b.before.state.matches, counts.matches]);
            }
            assert.equal(s.collect, !!policy.collect_samples && ['Source', 'Adapt'].includes(s.phase));
            if (s.collect) {
                const sample = JSON.parse(examples.find(e => e.effect === row.effect).sample_json);
                assert.equal(sample.schema, 'reflexcore.replay.sample.v2');
                assert.equal(sample.compatibility, kit.digest);
                assert.equal(sample.panel, s.phase === 'Source' ? 'SourceTrain' : 'TargetAdapt');
                assert.equal(b.observation.id, i + 1);
                assert.equal(b.observation.panel, sample.panel);
                assert.deepEqual(a.episode.observation, b.observation);
                assert.equal(a.episode.chosen_id, goal);
                assert.deepEqual(sample.provenance, a.provenance);
                assert.equal(sample.selection, row.selection);
                assert.equal(sample.effect, row.effect);
                const fresh = 1 - Math.fround((b.issued - b.before.tick) / 1_500_000);
                const features = [1, 0, 0, Math.fround(fresh), 0.5, 0.5, 1, 0];
                assert.deepEqual(sample.features.map(Math.fround), features);
                assert.equal(b.observation.candidates.length, 2);
                for (const [index, option] of b.observation.candidates.entries()) {
                    assert.equal(option.id, index + 1);
                    assert.equal(option.legal, true);
                    assert.deepEqual(option.features.map(Math.fround), [...features.slice(0, -1), Number(option.id !== goal)]);
                }
                const metrics = [(start.matches - counts.matches) / start.matches,
                    Math.fround(a.after.tick - b.issued) / 30_000_000, 0.5, 0].map(Math.fround);
                assert.deepEqual(sample.metrics.map(Math.fround), metrics);
                assert.deepEqual(a.episode.witness.Verified.metrics.map(Math.fround), metrics);
                const candidate = b.observation.candidates[b.offer.selected - 1];
                observations.push({
                    input: candidate.features.map(Math.fround).filter((_, n) => n !== 3),
                    action: b.offer.selected, fraction: start.matches / start.count,
                    progress: metrics[0]
                });
            } else {
                assert.equal(b.observation, null);
                assert.equal(a.episode, null);
            }
        }
        const exact = rule.goal === 1;
        const final = ['TargetCheck', 45, exact ? 36 : 18];
        const expected = original
            ? [['ReopenTarget', 72, exact ? 24 : 48], ...(native ? [['NativeFind', 7, exact ? 3 : 4]] : []),
                ['ReopenSource', 35, exact ? 21 : 14], final]
            : [['Source', 70, exact ? 30 : 40], ['Adapt', 77, exact ? 55 : 33], ['Retain', 48, exact ? 24 : 32], final];
        assert.deepEqual(results, stoppedFind ? expected.slice(0, 1) : expected);
        const summary = { records: steps.length, samples: examples.length, results,
            interruption: stoppedFind ? 'toggle_without_search' : undefined };
        return { session: policy.session, run: policy.run, id: capsule.digest,
            kit: kit.digest, goal: rule.goal, observations, summary };
    } finally {
        db.close();
    }
}

// Count different outcomes for the same pre-action information. Do not assign
// a payoff to the unchosen filter or use a document ID to split the examples.
function compare(a, b) {
    assert.ok(a.kit === b.kit, 'Use one kit');
    assert.ok(a.session !== b.session, 'Repeated session');
    assert.ok(a.run !== b.run, 'Repeated run');
    assert.notEqual(a.goal, b.goal, 'Demonstrate both settings');
    for (const study of [a, b]) assert.equal(study.observations.length, 2, 'Both lessons require --learn');
    const rows = [...a.observations, ...b.observations];
    function groupBy(key) {
        const groups = Map.groupBy(rows, row => JSON.stringify(key(row)));
        const ambiguous = [...groups.values()].filter(g => g.some(row => row.progress !== g[0].progress));
        return { distinct: groups.size, different_progress: ambiguous.length };
    }
    return {
        samples: rows.length,
        excluding_age: groupBy(r => r.input),
        with_action: groupBy(r => [r.input, r.action]),
        with_action_and_match_fraction: groupBy(r => [r.input, r.action, r.fraction])
    };
}

const args = process.argv.slice(2);
const [first, second, flag] = args;
const stoppedFind = flag === '--stopped-find';
assert.ok(args.every(Boolean) && ([1, 2].includes(args.length) ||
    args.length === 3 && (stoppedFind || flag === '--compare-intents')),
    'Use check-replay.mjs <study> [return-study [--stopped-find] | other-study --compare-intents]');
const original = check(first);
if (flag === '--compare-intents') {
    console.log(JSON.stringify(compare(original, check(second))));
} else {
    const next = second && check(second, original, stoppedFind);
    console.log(JSON.stringify(original.summary));
    if (next) console.log(JSON.stringify(next.summary));
}
