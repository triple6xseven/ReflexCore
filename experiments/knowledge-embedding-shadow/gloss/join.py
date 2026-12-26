"""Join blinded retrieval with committed, per-record evidence; no live tools."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unicodedata

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import corpus
from evidence import LexicalEvidence

REVISION = 'fd2cfaea84ae6c16e0b7089b9d213d921c6a7760'
CATALOGUE_SHA = 'd319e139845a7b1ce739e0d6366e805e3d7b51ca1c4e77e2bd8eba5689b35415'


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def read(path):
    return json.loads(Path(path).read_bytes(), object_pairs_hook=corpus.strict_object,
                      parse_constant=corpus.reject_constant)


def write(path, value):
    with Path(path).open('x', encoding='utf-8') as file:
        json.dump(value, file, ensure_ascii=True, sort_keys=True, separators=(',', ':'), allow_nan=False)
        file.write('\n')


def identity(repo, binary):
    # Bind producer source, result source snapshot, and exact embedding catalogue.
    files = [HERE / name for name in ('join.py', 'prepare.py', 'evidence.py', 'evaluate.py')]
    files += [HERE.parent / name for name in ('corpus.py', 'encoder.py', 'evaluate.py')]
    files += [HERE.parent / 'portable-lexical' / name for name in ('Cargo.toml', 'Cargo.lock', 'main.rs')]
    require(subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=repo, text=True).strip() == REVISION,
            'baseline repo must be at exact snapshot')
    result = {'source': REVISION, 'catalogue': CATALOGUE_SHA,
              'files': {str(p.relative_to(HERE.parent)): sha(p) for p in files},
              'lexical_source': {name: hashlib.sha256(subprocess.check_output(['git', 'show', REVISION+':src/'+name], cwd=repo)).hexdigest() for name in ('repository_knowledge.rs','repository_knowledge_query.rs','repository_knowledge_rank.rs')}}
    return hashlib.sha256(json.dumps(result, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def valid_query(query):
    return isinstance(query, str) and 1 <= len(query.encode('utf-8')) <= 128 and not any(
        unicodedata.category(c) in {'Cc', 'Cf', 'Cs'} for c in query)


def index(rows, name):
    require(isinstance(rows, list) and all(isinstance(r, dict) for r in rows), f'invalid {name}')
    out = {r['id']: r for r in rows}
    require(len(out) == len(rows), f'duplicate {name} IDs')
    return out


def lexical(binary, repo, scope, query):
    if not valid_query(query):
        return {'ids': [], 'statuses': [], 'eligible': False}
    records = json.loads(subprocess.check_output([str(binary), scope, query], cwd=repo, timeout=15))
    return {'ids': [r['id'] for r in records], 'statuses': [r['status'] for r in records], 'eligible': True}


def run(args):
    source_hash = identity(args.repo, args.binary)
    if args.phase == 'final':
        require(args.frozen and args.frozen.is_file(), 'final requires frozen calibration config')
        require(args.frozen_sha and sha(args.frozen) == args.frozen_sha, 'frozen config digest mismatch')
    else:
        require(not args.frozen and not args.frozen_sha, 'calibration cannot consume final config')
    require(sha(args.catalogue) == CATALOGUE_SHA, 'unexpected embedding catalogue')
    rows = corpus.load_corpus(args.repo, REVISION)
    record_map = {(r['scope'], r['id']): r['topic'] for r in rows}
    require(len(record_map) == 105 and len(rows) == 105, 'unexpected committed corpus')
    embedding_catalogue = read(args.catalogue)
    require({(r['scope'], r['id']): r['topic'] for r in embedding_catalogue} == record_map,
            'embedding/source catalogue mismatch')
    catalogue = [{k: r[k] for k in ('scope', 'topic', 'id')} for r in rows]
    blind = index(read(args.blind), 'blind')
    gold = index(read(args.gold), 'gold')
    translations = read(args.translations)
    paired = read(args.paired)
    require(paired['schema'] == 'reflexcore.gloss-e5.paired.v1' and paired['catalogue_sha256'] == CATALOGUE_SHA and paired['panel_sha256'] == sha(args.blind) and paired['translations_sha256'] == sha(args.translations), 'paired inputs not bound')
    require(paired['batch_size'] == 1 and paired['dimensions'] == 384 and all(paired['truncation'][view]['count'] == 0 and not any(r['truncated'] for r in paired['truncation'][view]['rows'].values()) for view in ('original','gloss')), 'truncated paired inputs')
    scores = index(paired['rows'], 'paired')
    require(set(blind) == set(gold) == set(translations) == set(scores), 'input IDs do not agree')
    engine = LexicalEvidence(rows)
    panel, baseline = [], []
    for key, q in blind.items():
        label, pair, gloss = gold[key], scores[key], translations[key]
        require(set(q) == {'id','scope','query'} and all(q[k] == label[k] for k in q), 'wrong blind projection')
        scope = q['scope']
        require(scope in ('bridge','mcp','universal') and pair['scope'] == scope and valid_query(q['query']), 'invalid scope or query')
        require(isinstance(gloss, str) and 1 <= len(gloss.encode('utf-8')) <= 512 and all(unicodedata.category(c) not in {'Cc','Cf','Cs'} for c in gloss), 'invalid gloss')
        expected = label['expected_record_ids']
        require(bool(expected) != label['negative'] and all(record_map.get((scope,x)) == label['expected_topic'] for x in expected), 'foreign gold')
        if expected:
            h = hashlib.sha256((scope+':'+label['expected_topic']).encode()).hexdigest()[0]
            require(h in ('01234567' if args.phase=='cal' else '89abcdef'), 'split mismatch')
        else:
            require(label['expected_topic'] is None, 'negative topic')
        original, translated = pair['original_scores'], pair['gloss_scores']
        support_rows = engine.score(scope, gloss)
        support = {r['id']: r['score'] for r in support_rows}
        allowed = {r['id'] for r in rows if r['scope'] == scope}
        require(set(original) == set(translated) == set(support) == allowed and len(support) == len(support_rows), 'scope/candidate mismatch')
        rec_scores = [{'id':rid,'original':original[rid],'gloss':translated[rid],'lexical':support[rid]} for rid in sorted(allowed)]
        # Original exact reader remains authoritative; shadow score never changes its answer.
        rs = lexical(args.binary, args.repo, scope, q['query'])
        gs = lexical(args.binary, args.repo, scope, gloss)
        for hit in rs['ids'] + gs['ids']:
            require(hit in allowed, 'lexical scope escape')
        panel.append({'id':key,'lang':'ru','scope':scope,'gold':expected,'scores':rec_scores})
        baseline.append({'id':key,'gold':expected,'original':rs,'gloss':gs})
    require(len(panel) == (16 if args.phase=='cal' else 20), 'panel size mismatch')
    require(sum(bool(p['gold']) for p in panel) == (10 if args.phase=='cal' else 12), 'positive size mismatch')
    args.output.mkdir(parents=True, exist_ok=True)
    write(args.output / (args.phase+'-catalogue.json'), catalogue)
    write(args.output / (args.phase+'-panel.json'), panel)
    write(args.output / (args.phase+'-baselines.json'), baseline)
    write(args.output / (args.phase+'-source.json'), {'identity':source_hash,'paired_sha':sha(args.paired),'gold_sha':sha(args.gold),'blind_sha':sha(args.blind),'translation_sha':sha(args.translations),'binary_sha':sha(args.binary)})
    print(source_hash)


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('phase',choices=['cal','final'])
    for arg in ('repo','binary','catalogue','blind','gold','translations','paired','output'):
        p.add_argument('--'+arg,type=Path,required=True)
    p.add_argument('--frozen',type=Path)
    p.add_argument('--frozen-sha')
    run(p.parse_args())
