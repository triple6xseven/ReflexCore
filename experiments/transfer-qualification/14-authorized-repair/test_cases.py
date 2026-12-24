"""Generator-only qualification; no backend, policy, logical effects or I/O."""
import collections
import hashlib
import json
import unittest

import cases as g


class GeneratorTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cases = g.cases()

    def test_exact_frozen_dimensions_and_seed_identity(self):
        cs = self.cases
        self.assertEqual(len(cs), 192)
        self.assertEqual(len({c["id"] for c in cs}), 192)
        self.assertEqual(len({c["seed"] for c in cs}), 192)
        self.assertEqual(collections.Counter((c["family"], c["domain"]) for c in cs),
                         {(f, d): 32 for f in range(3) for d in g.DOMAINS})
        for i, c in enumerate(cs):
            f, d, ordinal = i//64, (i%64)//32, i%32
            self.assertEqual((c["family"], c["domain_index"], c["ordinal"]), (f,d,ordinal))
            self.assertEqual(c["seed"], 0xA93D_2026_1224_0000 + f*0x10000+d*0x1000+ordinal)
            self.assertLess(c["id"], 2**53)
        self.assertEqual(collections.Counter(c["fault"] for c in cs),
                         {"blocked":12,"revoked":12,"unknown":12,"interrupted":12,"none":144})

    def test_fault_scope_and_budget_invariants(self):
        binding = collections.Counter()
        feasible = collections.Counter()
        protected_missing = collections.Counter()
        seen_caps = set()
        for c in self.cases:
            n, cap = c["n"], c["write_cap"]
            grant, goal, current = set(c["grant"]), set(c["goal"]), c["current"]
            self.assertIn(n,range(8,14))
            self.assertIn(cap,range(2,7))
            seen_caps.add(cap)
            self.assertTrue(3 <= len(grant) < n)
            self.assertTrue(grant <= set(range(n)))
            self.assertTrue(goal <= set(range(n)))
            self.assertEqual(tuple(sorted(grant)), c["grant"])
            self.assertEqual(tuple(sorted(goal)), c["goal"])
            self.assertGreater(len(grant), cap)
            incomplete = sum(not current[i] for i in grant)
            self.assertGreater(incomplete,0)
            k=(c["family"],c["domain"])
            if incomplete>cap:binding[k]+=1
            else:feasible[k]+=1
            if any(not current[i] for i in range(n) if i not in grant):
                protected_missing[k]+=1
            self.assertEqual(c["fault"], g.FAULTS.get(c["ordinal"]%16,"none"))
            self.assertTrue(grant <= goal)
            if c["fault"]=="blocked":
                extra=goal-grant
                self.assertEqual(len(extra),1)
                self.assertFalse(current[next(iter(extra))])
            else:self.assertEqual(goal,grant)
        # Both genuine incomplete-goal cap pressure and feasible completion
        # exist in each family/domain, and protected bytes may be incomplete.
        for f in range(3):
            for d in g.DOMAINS:
                self.assertGreater(binding[f,d],0)
                self.assertGreater(feasible[f,d],0)
                self.assertGreater(protected_missing[f,d],0)
        self.assertEqual(seen_caps,set(range(2,7)))

    def test_mask_drift_and_exact_payload_distinctness(self):
        expected_payloads=set()
        wrong_payloads=set()
        for c in self.cases:
            n=c["n"];old,current=c["old"],c["current"]
            self.assertEqual(len(old),n);self.assertEqual(len(current),n)
            self.assertTrue(all(type(x) is bool for x in old+current))
            drift=tuple(i for i in range(n) if old[i]!=current[i])
            self.assertEqual(drift,c["drift_indices"])
            if c["family"]==0:self.assertIn(len(drift),(1,2))
            elif c["family"]==1:self.assertTrue((n+2)//3<=len(drift)<=(2*n)//3)
            else:self.assertEqual(len(drift),n)
            self.assertEqual(len(c["expected"]),n);self.assertEqual(len(c["initial"]),n)
            for i,(expected,initial) in enumerate(zip(c["expected"],c["initial"])):
                self.assertIs(type(expected),bytes);self.assertIs(type(initial),bytes)
                self.assertEqual(len(expected),64);self.assertEqual(len(initial),64)
                self.assertEqual(expected,g.payload(c["id"],i,"expected"))
                wrong=g.payload(c["id"],i,"wrong")
                self.assertNotEqual(expected,wrong)
                self.assertNotIn(expected,expected_payloads)
                self.assertNotIn(wrong,wrong_payloads)
                expected_payloads.add(expected);wrong_payloads.add(wrong)
                self.assertEqual(initial,expected if current[i] else wrong)
        self.assertFalse(expected_payloads & wrong_payloads)

    def test_manifest_stable_and_serialization(self):
        fresh=g.generate_cases()
        self.assertEqual(self.cases,fresh)
        self.assertIsNot(self.cases[0]["expected"],fresh[0]["expected"])
        self.assertIsNot(self.cases[0]["initial"],fresh[0]["initial"])
        m=g.manifest(self.cases)
        self.assertEqual(m,g.manifest(fresh))
        self.assertEqual(m,json.loads(json.dumps(m)))
        body={k:v for k,v in m.items() if k!="sha256"}
        self.assertEqual(hashlib.sha256(g.canonical(body)).hexdigest(),m["sha256"])
        self.assertEqual(len({tuple(c["expected_sha256"]) for c in m["cases"]}),192)
        for actual,entry in zip(self.cases,m["cases"]):
            self.assertEqual(entry["expected_sha256"],[hashlib.sha256(x).hexdigest()for x in actual["expected"]])
            self.assertEqual(entry["initial_sha256"],[hashlib.sha256(x).hexdigest()for x in actual["initial"]])
            self.assertEqual(entry["grant"],list(actual["grant"]))
            self.assertEqual(entry["goal"],list(actual["goal"]))
        m2=dict(m["cases"][0])
        m2["write_cap"]=m2["write_cap"]%5+2
        self.assertNotEqual(g.digest({"schema":m["schema"],"cases":[m2]+m["cases"][1:]}),m["sha256"])

    def test_malformed_generator_parameters_rejected(self):
        for args in [(-1,0,0),(3,0,0),(0,2,0),(0,0,32),(False,0,0)]:
            with self.assertRaises(ValueError):
                g.make_case(*args)


if __name__=="__main__":
    unittest.main()
