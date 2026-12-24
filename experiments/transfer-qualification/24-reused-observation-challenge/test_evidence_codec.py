import json,pathlib,tempfile,unittest
import evidence_codec as x
class TestCodec(unittest.TestCase):
 def test_roundtrip(self):
  with tempfile.TemporaryDirectory() as d:
   r=pathlib.Path(d);s=r/'s';s.mkdir();(s/'a.json').write_bytes(b'{"x":[1,2]}\n');(s/'report.json').write_bytes(b'{}\n')
   x.pack(s,r/'c');x.unpack(r/'c',r/'out')
   self.assertEqual({p.name:p.read_bytes() for p in s.iterdir()},{p.name:p.read_bytes() for p in (r/'out').iterdir()})
 def test_tamper_fails(self):
  with tempfile.TemporaryDirectory() as d:
   r=pathlib.Path(d);s=r/'s';s.mkdir();(s/'a.json').write_bytes(b'{}\n');x.pack(s,r/'c')
   p=next((r/'c').glob('*.b64'));p.write_bytes(b'YQ==\n')
   with self.assertRaises(ValueError):x.unpack(r/'c',r/'out')
if __name__=='__main__':unittest.main()
