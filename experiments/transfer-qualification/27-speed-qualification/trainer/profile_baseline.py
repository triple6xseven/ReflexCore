import cProfile,pstats,io,os
from fixture import setup
r,k,args,pin=setup(os.environ["STUDIES"])
current=r._bank(k,args['current_pairs'],args['current_fit_ids'],False)
replay=r._bank(k,args['replay_pairs'],args['replay_fit_ids'],True)
w=k._checked_model(args['prior_model'])[0]
p=cProfile.Profile()
p.enable(); models,trace=r._train(k,current,replay,w); p.disable()
assert trace==pin['schedule_sha256']
assert {n:r.digest(v) for n,v in models.items()}==pin['model_sha256']
s=io.StringIO();pstats.Stats(p,stream=s).strip_dirs().sort_stats('tottime').print_stats(18)
print(s.getvalue())
print("rank features",sum(sum(t!=0.0 for t in r.VEC.unpack_from(b[1],i*r.VEC.size)[:22]) for b in (current,replay) for i in range(len(b[0])))/sum(len(b[0]) for b in (current,replay)))
print(os.sched_getaffinity(0))
