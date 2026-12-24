"""Fixed-size, versioned binary planning request/response; generated input only.

No action/authorization semantics. One scoped eight-record decision at a time.
"""
import struct
REQUEST=struct.Struct('<4sQ8B3I5B3s')  # 40 bytes
RESPONSE=struct.Struct('<4sQBB2sQ6q') # 72 bytes
MAGIC=b'RFX1'
OK=b'RFR1'
def request(case,prior,observed,*,impute=False):
    if (len(case['graph'])!=8 or len(prior)!=8 or any(type(b) is not bool for b in prior)
        or type(impute) is not bool or type(case['id']) is not int or not 0<=case['id']<2**64
        or type(case['cap']) is not int or not 1<=case['cap']<=8 or len(case['weights'])!=3
        or any(type(w) is not int or not 1<=w<2**32 for w in case['weights'])):
        raise ValueError('shape or bounded input')
    parents=[];closure=[]
    for i,edges in enumerate(case['graph']):
        if type(edges) not in (tuple,list) or any(type(j) is not int or not 0<=j<i for j in edges) or len(set(edges))!=len(edges):
            raise ValueError('invalid DAG')
        p=sum(1<<j for j in edges);parents.append(p)
        reach=1<<i
        for j in edges:reach|=closure[j]
        closure.append(reach)
    scope=closure[5]|closure[6]|closure[7]
    if (type(observed) not in (tuple,list) or len(observed) not in (0,2)
        or any(type(i) is not int or not 0<=i<8 or not scope&(1<<i) or type(b) is not bool for i,b in observed)
        or len({i for i,b in observed})!=len(observed)):
        raise ValueError('invalid observation')
    pm=sum(1<<i for i,b in enumerate(prior) if b)
    mask=sum(1<<i for i,b in observed);values=sum(1<<i for i,b in observed if b)
    return REQUEST.pack(MAGIC,case['id'],*parents,*case['weights'],case['cap'],pm,mask,values,int(impute),b'\0'*3)
def error(id):return RESPONSE.pack(OK,id,1,255,b'\0\0',0,*([0]*6))
def decode(frame):
    if len(frame)!=REQUEST.size:raise ValueError('frame size')
    magic,id,*f=REQUEST.unpack(frame)
    parents=f[:8];weights=f[8:11];cap,prior,mask,values,flags,reserved=f[11:]
    if magic!=MAGIC or reserved!=b'\0'*3 or flags not in (0,1) or values&~mask or any(p>>i for i,p in enumerate(parents)):
        raise ValueError('frame semantics')
    return id,parents,weights,cap,prior,mask,values,bool(flags)
def unpack_response(b):
    magic,id,status,best,reserved,den,*nums=RESPONSE.unpack(b)
    if magic!=OK or reserved!=b'\0\0' or status not in (0,1):raise ValueError('response envelope')
    if status==1:
        if best!=255 or den or any(nums):raise ValueError('error leaked result')
    elif best not in range(6) or den<=0 or best!=max(range(6),key=lambda i:nums[i]):
        raise ValueError('result shape or tie')
    return id,status,best,den,nums
