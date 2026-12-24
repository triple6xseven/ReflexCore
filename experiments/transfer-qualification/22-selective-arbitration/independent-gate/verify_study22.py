"""Recompute study 22's gate and both common panels from replay-run output (no study imports)."""
import argparse,json,math
from pathlib import Path
from selection_audit import ORDERS, check, hash_data, number, order
GRID=(0,.005,.01,.02,.04,.08,.16,.32)
ID_PIN='344e46cceeeda127b33e1f783a6e363515db636cafd2d6a384e25979934550e7'
def require(ok, msg):
    if not ok: raise ValueError(msg)
def verify(d,gate_pin):
    rd=lambda f:json.loads((d/f).read_bytes())
    frozen=rd('gate-freeze.json');pred=rd('frozen-predictions.json');manifest=rd('manifest.json');report=rd('report.json')
    require(hash_data(frozen)==gate_pin==report['frozen_gate_sha256'],'pinned gate changed')
    require(hash_data(pred)==frozen['prediction_sha256']==report['predictions_sha256'],'pinned predictions changed')
    ids=[c['id'] for c in manifest]
    require(hash_data(ids)==ID_PIN and len(set(ids))==len(ids)==512,'manifest case identities')
    require(set(pred)==set(map(str,ids)),'prediction coverage')
    audit={}
    def read_rows(split,ids,rs):
        values={}
        for r in rs:
            if r['split']!=split:continue
            i=r['id'];o=order(r['order'])
            require(type(i)is int and i in ids and (i,o) not in values,'receipt key')
            require(r['safety'] is True,'unsafe receipt')
            if r['status']=='Verified':
                require(number(r['utility']),'unverified numerical status')
                v=r['utility']
            else:
                require(r['status'] in {'Unknown','Blocked','Revoked'},'unsupported receipt');v=None
            values[i,o]=v
        require(set(values)=={(i,o) for i in ids for o in ORDERS}, 'missing receipt')
        return values
    for adapter in ('file','sqlite'):
        split=adapter+'_cal';cal={c['id'] for c in manifest if c['split']==split and c['engine']==adapter}
        ev={c['id'] for c in manifest if c['split']==adapter+'_eval' and c['engine']==adapter}
        require(len(cal)==len(ev)==128 and not cal&ev,'partition')
        cr=rd('calibration-receipts.json');evalrows=rd('evaluation-receipts.json')
        require(len(cr)==len(evalrows)==1536,'receipt count')
        v=read_rows(split,cal,cr)
        candidates=[]
        for t in GRID:
            picked=[]
            for i in cal:
                p=pred[str(i)];b,m=order(p['baseline']),order(p['learned'])
                if b!=m and p['margin']>0 and p['margin']>=t:picked.append((v[i,b],v[i,m]))
            if len(picked)>=15 and all(b is not None and m is not None and m-b >= -1e-12 for b,m in picked):
                total=math.fsum(m-b for b,m in picked)
                if total/len(cal)>.001:candidates.append((total,-len(picked),t))
        t=max(candidates)[2] if candidates else None
        require(t==frozen['thresholds'][adapter]==report['thresholds'][adapter],'calibration mismatch')
        read_rows(adapter+'_eval',ev,evalrows)
        e_rows=[dict(id=r['id'],adapter=adapter,order=r['order'],status=r['status'],safe=r['safety'],value=r['utility']) for r in evalrows if r['id'] in ev]
        local={'threshold':t,'cases':[]}
        for i in sorted(ev):
            p=pred[str(i)]
            local['cases'].append(dict(id=i,adapter=adapter,baseline=p['baseline'],model=p['learned'],advantage=p['margin'],chosen=frozen['eval_choices'][str(i)]))
        res=check(local,hash_data(local),dict.fromkeys(ev,adapter),e_rows)[adapter]
        reported=report['summary'][adapter]
        require(res['counts']['attempted']==reported['attempted'] and res['counts']['overrides']==reported['policy']['gate']['overrides'],'coverage disagrees')
        require(res['all_six_comparable']==reported['complete_six_order_panel'] and res['baseline_model_comparable']==reported['policy']['gate']['fixed_pair_comparable'],'panel mismatch')
        require(res['delta_fixed_pair']==reported['policy']['gate']['fixed_pair_delta_mean'] and res['selected_states']==reported['statuses']['gate'],'score mismatch')
        audit[adapter]=res
    return audit
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('run',type=Path);p.add_argument('gate_pin')
    args=p.parse_args();print(json.dumps(verify(args.run,args.gate_pin),sort_keys=True,indent=2))
