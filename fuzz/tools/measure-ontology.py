"""Sample RSS during each scaling row; values are sampled, not allocator totals."""
import subprocess,sys,time,json,threading,queue,os
from pathlib import Path
child=subprocess.Popen([sys.argv[1]],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding='utf8');rows=queue.Queue();peak=0;start=time.monotonic()
def read():
 for line in child.stdout:rows.put(line)
threading.Thread(target=read,daemon=True).start()
threading.Thread(target=lambda: [sys.stderr.write(s) for s in child.stderr],daemon=True).start()
try:
 while child.poll() is None or not rows.empty():
  if os.name=='nt' and child.poll() is None:
   import ctypes
   from ctypes import wintypes
   class Counters(ctypes.Structure):
    _fields_=[('cb',wintypes.DWORD),('faults',wintypes.DWORD)]+[(n,ctypes.c_size_t) for n in ['peak','working','q1','q2','q3','q4','page','peakpage']]
   c=Counters();c.cb=ctypes.sizeof(c);fn=ctypes.windll.psapi.GetProcessMemoryInfo;fn.argtypes=[wintypes.HANDLE,ctypes.POINTER(Counters),wintypes.DWORD]
   if fn(wintypes.HANDLE(int(child._handle)),ctypes.byref(c),c.cb):peak=max(peak,c.working)
  elif os.name!='nt':
   try:peak=max(peak,int(Path(f'/proc/{child.pid}/statm').read_text().split()[1])*os.sysconf('SC_PAGE_SIZE'))
   except FileNotFoundError:pass
  while not rows.empty():
   row=json.loads(rows.get());row['sampled_peak_rss_bytes']=peak;row['sampling_interval_ms']=10;print(json.dumps(row),flush=True);peak=0
  if time.monotonic()-start>120:raise TimeoutError('scaling supervisor')
  time.sleep(.01)
finally:
 if child.poll() is None:child.kill();child.wait()
raise SystemExit(child.returncode)
