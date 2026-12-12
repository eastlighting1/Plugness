"""Bound the portable test process, including a non-returning target."""
import argparse,subprocess,time,json,os
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('exe');p.add_argument('target');p.add_argument('--seconds',type=int,default=0);p.add_argument('--timeout',type=int);p.add_argument('--memory-mib',type=int,default=2048);a=p.parse_args()
limit=a.timeout or (30 if a.seconds==0 else a.seconds*(20 if a.target=='all' else 1)+60)
started=time.monotonic();child=subprocess.Popen([a.exe,a.target,str(a.seconds)])
peak=0
try:
 while child.poll() is None:
  elapsed=time.monotonic()-started
  if os.name=='nt':
   import ctypes
   from ctypes import wintypes
   class Counters(ctypes.Structure):
    _fields_=[('cb',wintypes.DWORD),('PageFaultCount',wintypes.DWORD)]+[(n,ctypes.c_size_t) for n in ['PeakWorkingSetSize','WorkingSetSize','QuotaPeakPagedPoolUsage','QuotaPagedPoolUsage','QuotaPeakNonPagedPoolUsage','QuotaNonPagedPoolUsage','PagefileUsage','PeakPagefileUsage']]
   c=Counters();c.cb=ctypes.sizeof(c)
   fn=ctypes.windll.psapi.GetProcessMemoryInfo;fn.argtypes=[wintypes.HANDLE,ctypes.POINTER(Counters),wintypes.DWORD]
   if not fn(wintypes.HANDLE(int(child._handle)),ctypes.byref(c),c.cb):raise OSError('cannot measure child memory')
   rss=c.WorkingSetSize
  else:
   try:rss=int(Path(f'/proc/{child.pid}/statm').read_text().split()[1])*os.sysconf('SC_PAGE_SIZE')
   except FileNotFoundError:continue
  peak=max(peak,rss)
  if elapsed>limit or rss>a.memory_mib*1024*1024:
   child.kill();child.wait();raise RuntimeError(f'supervisor limit: elapsed={elapsed} rss={rss}')
  time.sleep(.05)
finally:
 if child.poll() is None:child.kill();child.wait()
print(json.dumps({'target':a.target,'elapsed_seconds':round(time.monotonic()-started,3),'peak_rss_bytes':peak,'exit':child.returncode}))
raise SystemExit(child.returncode)
