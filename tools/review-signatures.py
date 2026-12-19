"""Local review reproducibility. No downloads. Uses a previously obtained public
poe2pricer source zip as a read-only corpus. Emits only an optional lookup index,
not PNGs, raw feature maps, or training screenshots. Do not auto-publish."""
from pathlib import Path
import json,hashlib,sys,gzip
m=Path(__file__).resolve().parent.parent/'animori-market/src'
import zipfile
z=zipfile.ZipFile(sys.argv[1])
import cv2,numpy as np,collections
root='poe2pricer-main/data/catalog/'
meta=json.loads(z.read(root+'catalog.json'))['items']
def points(a):
 size=16;res=[]
 hh,ww=a.shape[:2]
 b=(np.arange(16)+0.5)/size
 y=np.floor((b[:,None]+np.array([-.019,0,.019]))*hh).astype(int).ravel()
 x=np.floor((b[:,None]+np.array([-.019,0,.019]))*ww).astype(int).ravel()
 return a[y[:,None],x[None,:],:3].reshape(16,3,16,3,3).mean(axis=(1,3)).reshape(256,3)
def colors(n):
 img=cv2.imdecode(np.frombuffer(z.read(root+n['image']),np.uint8),cv2.IMREAD_UNCHANGED)
 if img.shape[2]==4:
  alpha=img[:,:,3:]/255
  img=(img[:,:,:3]*alpha+14*(1-alpha)).astype('uint8')
 return points(img)
def process(x):
 a=x.copy()
 w=np.ones((16,16));w[[0,-1],:]=0;w[:,[0,-1]]=0;w[:4,:5]*=.4;w=w.reshape(1,256,1);a=(a-(a*w).sum(axis=1,keepdims=True)/w.sum())*w
 a=a.reshape(-1,16,16,3);a=a-0.80*(np.roll(a,1,1)+np.roll(a,-1,1)+np.roll(a,1,2)+np.roll(a,-1,2))/4;return a.reshape(-1,768)
def sparse(n):
 a=0x38af824b;v=[]
 for i in range(n*32):
  a=(a*1664525+1013904223)&0xffffffff;v.append((a>>12)%768)
 return np.array(v).reshape(n,32)
allcol=np.stack([colors(n) for n in meta])
proj=sparse(512)
def encode(a):
 a=process(a)
 m=np.tile(np.array([1.,-1.]),16)
 out=[(np.sum(a[:,r]*m[None,:],axis=1)>0) for r in proj]
 return np.array(out).T
des=encode(allcol)
from struct import pack
# 512 non-spatial similarity bits per public reference. No bitmap, crop,
# shape, private override, calibration screenshot or source asset is saved.
rows=bytearray()
ids,bases,_=json.loads(gzip.decompress((m/'trade-keys.gz').read_bytes()))
keys=set(ids)|{n.split('\x1f')[0] for n in bases}
amb=collections.Counter(n['image'] for n in meta)
count=collections.Counter()
for n,sig in zip(meta,des):
 key=n['nameEn'];valid=key in keys and amb[n['image']]==1
 code=hashlib.sha256(key.encode('utf8')).digest()[:8] if valid else bytes(8)
 rows+=pack('BB',n['width'],n['height'])+code+np.packbits(sig,bitorder='little').tobytes()
 count[(n['kind'],valid)]+=1
print(count)

target=Path(sys.argv[2])
if target.exists():
 assert target.read_bytes()==rows, "Index mismatch"
else:
 with target.open("xb") as f:f.write(rows)
print(hashlib.sha256(rows).hexdigest())
