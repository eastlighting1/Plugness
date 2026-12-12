"""Contain a trusted stdin-driven bridge and bound its captured evidence."""
import ctypes
import os
import signal
import subprocess
import threading


class WindowsJob:
    def __init__(self, process):
        from ctypes import wintypes as w
        class Basic(ctypes.Structure):
            _fields_=[('per_process',ctypes.c_int64),('per_job',ctypes.c_int64),
                      ('flags',w.DWORD),('minimum',ctypes.c_size_t),('maximum',ctypes.c_size_t),
                      ('active',w.DWORD),('affinity',ctypes.c_size_t),('priority',w.DWORD),('scheduling',w.DWORD)]
        class Io(ctypes.Structure):
            _fields_=[(name,ctypes.c_uint64) for name in ('reads','writes','other','read_bytes','write_bytes','other_bytes')]
        class Extended(ctypes.Structure):
            _fields_=[('basic',Basic),('io',Io),('process_memory',ctypes.c_size_t),
                      ('job_memory',ctypes.c_size_t),('peak_process',ctypes.c_size_t),('peak_job',ctypes.c_size_t)]
        self.api=ctypes.WinDLL('kernel32',use_last_error=True)
        self.api.CreateJobObjectW.argtypes=[ctypes.c_void_p,w.LPCWSTR]
        self.api.CreateJobObjectW.restype=w.HANDLE
        self.api.SetInformationJobObject.argtypes=[w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD]
        self.api.AssignProcessToJobObject.argtypes=[w.HANDLE,w.HANDLE]
        self.api.CloseHandle.argtypes=[w.HANDLE]
        self.handle=self.api.CreateJobObjectW(None,None)
        if not self.handle:raise ctypes.WinError(ctypes.get_last_error())
        limits=Extended();limits.basic.flags=0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        if (not self.api.SetInformationJobObject(self.handle,9,ctypes.byref(limits),ctypes.sizeof(limits))
                or not self.api.AssignProcessToJobObject(self.handle,w.HANDLE(int(process._handle)))):
            error=ctypes.WinError(ctypes.get_last_error());self.close();raise error

    def close(self):
        if self.handle:
            handle=self.handle;self.handle=None
            self.api.CloseHandle(handle)


def run_bridge(executable, payload, env, cwd, timeout):
    if type(timeout) is not int or not 1 <= timeout <= 3600:
        raise ValueError('bridge timeout must be 1..3600 seconds')
    if len(payload)>4*1024*1024:raise ValueError('bridge request exceeds bound')
    proc=subprocess.Popen([str(executable)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE,env=env,cwd=cwd,
                          start_new_session=os.name!='nt',
                          creationflags=subprocess.CREATE_NO_WINDOW if os.name=='nt' else 0)
    job=None
    def terminate():
        if job:job.close()
        elif os.name!='nt':
            try:os.killpg(proc.pid,signal.SIGKILL)
            except ProcessLookupError:pass
        else:proc.kill()
    buffers=[bytearray(),bytearray()];overflow=threading.Event()
    def collect(stream,index,limit):
        while chunk:=stream.read(65536):
            if len(buffers[index])+len(chunk)>limit:
                overflow.set();terminate();break
            buffers[index].extend(chunk)
    threads=[]
    try:
        # Trusted bridge cannot spawn hosts before receiving its stdin request.
        if os.name=='nt':job=WindowsJob(proc)
        for index,stream,limit in [(0,proc.stdout,32*1024*1024),(1,proc.stderr,1024*1024)]:
            thread=threading.Thread(target=collect,args=(stream,index,limit),daemon=True)
            thread.start();threads.append(thread)
        def send():
            try:proc.stdin.write(payload);proc.stdin.close()
            except (BrokenPipeError,OSError,ValueError):pass
        writer=threading.Thread(target=send,daemon=True)
        writer.start();threads.append(writer)
        proc.wait(timeout=timeout)
        terminate()  # Successful bridge exit must not leave host grandchildren.
        for thread in threads:thread.join(timeout=5)
        if any(t.is_alive() for t in threads) or overflow.is_set():
            raise ValueError('bridge output exceeds bounded capture')
        return subprocess.CompletedProcess([str(executable)],proc.returncode,bytes(buffers[0]),bytes(buffers[1]))
    finally:
        terminate()
        try:proc.wait(timeout=5)
        except subprocess.TimeoutExpired:proc.kill();proc.wait()
        for stream in (proc.stdin,proc.stdout,proc.stderr):
            stream.close()
