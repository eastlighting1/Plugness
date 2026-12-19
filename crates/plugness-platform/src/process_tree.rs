//! Startup-time subprocess containment. Not a network/filesystem sandbox.
//! Windows children are born in a non-breakaway Job; Linux children start a new
//! process group. Linux descendants deliberately escaping via setsid/setpgid,
//! privileged actors and external broker-created processes are outside scope.
use std::{ffi::OsString, fs::File, io, path::Path, process::ExitStatus};

/// Windows gives an ordinary `Command` child every inheritable handle of this
/// process. While a contained child is created, its pipe ends are inheritable.
/// An ordinary child started in that moment would keep them open, and the pipes
/// of the contained child would not end when it does. Contained children name
/// their handles, so they share this lock; an ordinary start takes it alone.
#[cfg(windows)]
static SPAWN: std::sync::RwLock<()> = std::sync::RwLock::new(());

/// Start an ordinary child without passing on the pipes of a contained child.
/// Use this in place of the `std` methods in a process that also starts
/// contained children.
pub trait SpawnAlone {
    fn spawn_alone(&mut self) -> io::Result<std::process::Child>;
    /// Like `Command::output`: no input, both outputs captured.
    fn output_alone(&mut self) -> io::Result<std::process::Output>;
}
impl SpawnAlone for std::process::Command {
    fn spawn_alone(&mut self) -> io::Result<std::process::Child> {
        #[cfg(windows)]
        let _alone = SPAWN.write().unwrap_or_else(|e| e.into_inner());
        self.spawn()
    }
    fn output_alone(&mut self) -> io::Result<std::process::Output> {
        use std::process::Stdio;
        self.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn_alone()?
            .wait_with_output()
    }
}

/// Fresh observation of an owned, still-running native container. Constructible
/// only by the launcher; callers must request it again for every invocation.
pub struct Containment {
    read_root: std::path::PathBuf,
    writable_roots: Vec<std::path::PathBuf>,
    identity: crate::process_identity::Identity,
}
impl Containment {
    pub fn read_root(&self)->&Path { &self.read_root }
    pub fn writable_roots(&self)->&[std::path::PathBuf] { &self.writable_roots }
    pub fn network_denied(&self)->bool { true }
    pub fn identity(&self)->&crate::process_identity::Identity { &self.identity }
}

pub struct ContainedChild {
    pub stdin: Option<File>,
    pub stdout: Option<File>,
    pub stderr: Option<File>,
    inner: native::Child,
    recovery_token: String,
}
impl ContainedChild {
    pub fn live_containment(&self)->io::Result<Option<Containment>> {
        #[cfg(windows)] {
            let Some((read_root,writable_roots))=self.inner.live_scope()? else{return Ok(None)};
            let identity=self.recovery_identity()?.ok_or_else(||io::Error::other("contained process exited"))?;
            Ok(Some(Containment{read_root,writable_roots,identity}))
        }
        #[cfg(target_os="linux")] {
            let Some((read_root,writable_roots,identity))=self.inner.live_scope()? else{return Ok(None)};
            Ok(Some(Containment{read_root,writable_roots,identity}))
        }
        #[cfg(not(any(windows,target_os="linux")))] { Ok(None) }
    }
    /// The environment of this process, for a child that is Plugness itself.
    /// Windows keeps entries that no child can be given by name, such as the
    /// `=C:` that cmd.exe sets for the current directory of a drive. One such
    /// entry must not stop the child, so they are left out.
    pub fn inherited_environment() -> Vec<(OsString, OsString)> {
        passable(std::env::vars_os())
    }
    /// No arguments or shell. Environment is explicit and does not inherit.
    /// Executable identity/hash and working-directory authorization are caller
    /// responsibilities. Failure never falls back to uncontained execution.
    pub fn spawn(program: &Path, cwd: &Path, env: &[(OsString, OsString)]) -> io::Result<Self> {
        Self::spawn_with_args(program, &[], cwd, env)
    }
    /// Short-lived protocol children keep the caller's exact environment.
    /// They remain owned by the live Job/process-group handle and are killed
    /// on drop, but do not expose a token for recovery after owner exit.
    pub fn spawn_ephemeral(program: &Path, cwd: &Path, env: &[(OsString, OsString)]) -> io::Result<Self> {
        if !program.is_absolute() || !cwd.is_absolute()
            || env.iter().any(|(key, _)| key == "PLUGNESS_PROCESS_GROUP_TOKEN") {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid ephemeral process inputs"));
        }
        native::spawn(program, &[], cwd, env)
    }
    /// Explicit argv, no shell expansion. Containment is not a filesystem or network sandbox.
    pub fn spawn_with_args(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<Self> {
        if !program.is_absolute() || !cwd.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "absolute process paths required",
            ));
        }
        let mut environment=env.to_vec();
        let supplied=environment.iter().find(|(name,_)|name=="PLUGNESS_PROCESS_GROUP_TOKEN").and_then(|(_,v)|v.to_str()).map(str::to_owned);
        let token=if let Some(token)=supplied {if token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid ownership token"))}token}else{let mut entropy=[0u8;32];getrandom::fill(&mut entropy).map_err(io::Error::other)?;entropy.iter().map(|b|format!("{b:02x}")).collect::<String>()};
        environment.retain(|(name,_)|name!="PLUGNESS_PROCESS_GROUP_TOKEN");environment.push(("PLUGNESS_PROCESS_GROUP_TOKEN".into(),token.clone().into()));
        let mut child = native::spawn(program, args, cwd, &environment)?;
        child.recovery_token = token;
        Ok(child)
    }
    #[cfg(windows)]
    pub fn spawn_appcontainer(program:&Path,args:&[OsString],cwd:&Path,env:&[(OsString,OsString)],context:crate::app_container::Context)->io::Result<Self>{
        if !program.is_absolute()||!cwd.is_absolute(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"absolute process paths required"))}
        let mut environment=env.to_vec();
        let supplied=environment.iter().find(|(name,_)|name=="PLUGNESS_PROCESS_GROUP_TOKEN").map(|(_,value)|value.to_str().map(str::to_owned).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"invalid ownership token"))).transpose()?;
        let token=if let Some(token)=supplied {if token.len()!=64||!token.bytes().all(|b|b.is_ascii_hexdigit()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid ownership token"))}token}else{let mut entropy=[0u8;32];getrandom::fill(&mut entropy).map_err(io::Error::other)?;entropy.iter().map(|b|format!("{b:02x}")).collect::<String>()};
        environment.retain(|(name,_)|name!="PLUGNESS_PROCESS_GROUP_TOKEN");environment.push(("PLUGNESS_PROCESS_GROUP_TOKEN".into(),token.clone().into()));
        // Windows lowbox creation expands this known-folder variable even when
        // the executable itself does not use it. Keep all other env explicit.
        if !environment.iter().any(|(name,_)|name.to_str().is_some_and(|s|s.eq_ignore_ascii_case("LOCALAPPDATA"))){
            environment.push(("LOCALAPPDATA".into(),crate::app_container::local_app_data()?));
        }
        let mut child=native::spawn_with_container(program,args,cwd,&environment,Some(context))?;child.recovery_token=token;Ok(child)
    }
    #[cfg(target_os="linux")]
    pub fn spawn_bubblewrap(args:&[OsString],cwd:&Path,env:&[(OsString,OsString)],context:crate::bubblewrap::Context)->io::Result<Self>{
        let (binary,argv)=context.command(args,cwd)?;
        let mut child=Self::spawn_with_args(&binary,&argv,cwd,env)?;
        child.inner.sandbox=Some(context);Ok(child)
    }
    pub fn recovery_identity(&self) -> io::Result<Option<crate::process_identity::Identity>> {
        if self.recovery_token.is_empty() {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "ephemeral child has no recovery identity"));
        }
        let mut identity = crate::process_identity::capture(self.id())?;
        if let Some(value) = &mut identity {
            value.group_token = Some(self.recovery_token.clone());
        }
        Ok(identity)
    }
    pub fn id(&self) -> u32 {
        self.inner.id()
    }
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        self.inner.try_wait()
    }
    pub fn kill(&mut self) -> io::Result<()> {
        self.inner.kill()
    }
    /// Observational probe only: a PID may be reused and is not an identity or
    /// authorization proof. Never used to choose a process to terminate.
    #[cfg(windows)]
    pub fn observe_pid_running(pid: u32) -> io::Result<bool> {
        native::observe_pid_running(pid)
    }
}

fn passable(values: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    let mut seen = std::collections::BTreeSet::new();
    values
        .into_iter()
        .filter(|(key, _)| {
            !cfg!(windows)
                || key.to_str().is_some_and(|key| {
                    valid_key(key.encode_utf16()) && seen.insert(key.to_ascii_uppercase())
                })
        })
        .collect()
}
fn valid_key(key: impl IntoIterator<Item = u16>) -> bool {
    let mut key = key.into_iter().peekable();
    key.peek().is_some() && key.all(|c| (33..=127).contains(&c) && c != b'=' as u16)
}
#[cfg(all(test, windows))]
mod environment_tests {
    use super::*;
    #[test]
    fn entries_that_windows_hides_do_not_stop_a_child() {
        let pair = |key: &str, value: &str| (OsString::from(key), OsString::from(value));
        let given = [
            pair("=C:", "C:\\work"),
            pair("=ExitCode", "00000000"),
            pair("Path", "first"),
            pair("PATH", "second"),
            pair("ProgramFiles(x86)", "kept"),
            pair("\u{c774}\u{b984}", "not ASCII"),
        ];
        let program = std::env::current_exe().unwrap();
        let cwd = std::env::current_dir().unwrap();
        assert!(ContainedChild::spawn(&program, &cwd, &given).is_err());
        let kept = passable(given);
        assert_eq!(kept, [pair("Path", "first"), pair("ProgramFiles(x86)", "kept")]);
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::{
        mem::{size_of, zeroed},
        os::windows::{
            ffi::OsStrExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
            process::ExitStatusExt,
        },
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::{
            HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        Security::SECURITY_ATTRIBUTES,
        System::{
            JobObjects::{
                CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
                QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
            },
            Pipes::CreatePipe,
            Threading::{
                CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
                DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
                PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
                UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
    };
    pub(super) fn observe_pid_running(pid: u32) -> io::Result<bool> {
        use windows_sys::Win32::{
            Foundation::ERROR_INVALID_PARAMETER,
            System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE},
        };
        if pid == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid process id",
            ));
        }
        // SAFETY: read-only process handle acquisition; no inherited access and
        // no mutation by PID. A successful returned handle is owned below.
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                Ok(false)
            } else {
                Err(error)
            };
        }
        let process = owned(raw)?;
        // SAFETY: live SYNCHRONIZE handle, bounded zero-time observation.
        match unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } {
            WAIT_OBJECT_0 => Ok(false),
            WAIT_TIMEOUT => Ok(true),
            _ => Err(io::Error::last_os_error()),
        }
    }
    fn wide(value: &std::ffi::OsStr) -> io::Result<Vec<u16>> {
        let mut out: Vec<_> = value.encode_wide().collect();
        if out.contains(&0) || out.len() > 32766 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid process string",
            ));
        }
        out.push(0);
        Ok(out)
    }
    fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
        if handle.is_null() || handle as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: caller passes a newly-created successful owned Win32 handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
    fn pipe(parent_reads: bool) -> io::Result<(File, OwnedHandle)> {
        let mut read = null_mut();
        let mut write = null_mut();
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 1,
        };
        // SAFETY: valid output pointers and initialized security attributes.
        if unsafe { CreatePipe(&mut read, &mut write, &attributes, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let read = owned(read)?;
        let write = owned(write)?;
        let (parent, child) = if parent_reads {
            (read, write)
        } else {
            (write, read)
        };
        // SAFETY: parent is live; this removes inheritance only from parent end.
        if unsafe { SetHandleInformation(parent.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((File::from(parent), child))
    }
    struct Attributes {
        memory: Vec<usize>,
    }
    impl Attributes {
        fn pointer(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
            self.memory.as_mut_ptr().cast()
        }
        fn new(count:u32) -> io::Result<Self> {
            let mut bytes = 0;
            // SAFETY: documented size query with null list; output is writable.
            unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut bytes) };
            if bytes == 0 || bytes > 65536 {
                return Err(io::Error::other("invalid process attribute size"));
            }
            let mut memory = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            // SAFETY: aligned, initialized allocation covers the queried size.
            if unsafe {
                InitializeProcThreadAttributeList(memory.as_mut_ptr().cast(), count, 0, &mut bytes)
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { memory })
        }
    }
    impl Drop for Attributes {
        fn drop(&mut self) {
            // SAFETY: list was successfully initialized and backing memory is live.
            unsafe { DeleteProcThreadAttributeList(self.pointer()) };
        }
    }
    pub(super) struct Child {
        job: OwnedHandle,
        process: OwnedHandle,
        pid: u32,
        status: Option<ExitStatus>,
        container: Option<crate::app_container::Context>,
    }
    impl Child {
        pub fn live_scope(&self)->io::Result<Option<(std::path::PathBuf,Vec<std::path::PathBuf>)>> {
            let Some(context)=&self.container else{return Ok(None)};
            if self.status.is_some(){return Err(io::Error::other("container already stopped"))}
            // SAFETY: retained owned process handle, nonblocking state query.
            if unsafe {WaitForSingleObject(self.process.as_raw_handle(),0)}!=WAIT_TIMEOUT {
                return Err(io::Error::other("container process not active"));
            }
            let mut in_job=0;
            // SAFETY: both handles are retained native ownership handles.
            if unsafe {windows_sys::Win32::System::JobObjects::IsProcessInJob(self.process.as_raw_handle(),self.job.as_raw_handle(),&mut in_job)}==0 {
                return Err(io::Error::last_os_error());
            }
            if in_job==0{return Err(io::Error::other("container ownership lost"))}
            let scope=context.live_scope(self.process.as_raw_handle())?;
            // SAFETY: retained process handle; reject exit during ACL/token reads.
            if unsafe{WaitForSingleObject(self.process.as_raw_handle(),0)}!=WAIT_TIMEOUT {
                return Err(io::Error::other("container process exited during observation"));
            }
            Ok(Some(scope))
        }
        pub fn id(&self) -> u32 {
            self.pid
        }
        pub fn kill(&mut self) -> io::Result<()> {
            // SAFETY: job is owned/live and has JOB_OBJECT_TERMINATE access.
            if unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
        pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            if let Some(status) = self.status {
                return Ok(Some(status));
            }
            // SAFETY: process is owned/live; zero timeout is nonblocking.
            match unsafe { WaitForSingleObject(self.process.as_raw_handle(), 0) } {
                WAIT_TIMEOUT => return Ok(None),
                WAIT_OBJECT_0 => (),
                _ => return Err(io::Error::last_os_error()),
            }
            let mut code = 0;
            // SAFETY: process handle and exit-code output pointer are valid.
            if unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) } == 0 {
                return Err(io::Error::last_os_error());
            }
            self.kill()?; // normal leader exit also cleans remaining descendants.
            // SAFETY: this Win32 POD accounting structure permits all-zero init.
            let mut accounting: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { zeroed() };
            // SAFETY: live job and correctly-sized writable accounting buffer.
            if unsafe {
                QueryInformationJobObject(
                    self.job.as_raw_handle(),
                    JobObjectBasicAccountingInformation,
                    (&mut accounting as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if accounting.ActiveProcesses != 0 {
                return Ok(None);
            }
            if let Some(context)=self.container.as_mut(){context.finish()?;}
            self.container=None;
            let status = ExitStatus::from_raw(code);
            self.status = Some(status);
            Ok(Some(status))
        }
    }
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.kill();
        }
    } // job close is a second kernel cleanup boundary.
    pub(super) fn spawn(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        spawn_with_container(program,args,cwd,env,None)
    }
    pub(super) fn spawn_with_container(program:&Path,args:&[OsString],cwd:&Path,env:&[(OsString,OsString)],container:Option<crate::app_container::Context>)->io::Result<ContainedChild>{
        let executable = wide(program.as_os_str())?;
        let cwd = wide(cwd.as_os_str())?;
        // argv[0] only. Windows paths cannot contain quotes; refuse explicitly.
        if executable.contains(&(b'"' as u16)) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid executable path",
            ));
        }
        let mut command = vec![b'"' as u16];
        command.extend_from_slice(&executable[..executable.len() - 1]);
        command.push(b'"' as u16);
        // cmd.exe does not read the usual argument quoting. With `/s /c "text"`
        // it takes the text between the outer quotes as it is.
        let verbatim = (args.len() > 1
            && program.file_name().is_some_and(|n| n.eq_ignore_ascii_case("cmd.exe"))
            && args[args.len() - 2].eq_ignore_ascii_case("/c"))
        .then(|| args.len() - 1);
        for (index, arg) in args.iter().enumerate() {
            let arg = wide(arg)?;
            if let Some(last) = verbatim {
                command.push(b' ' as u16);
                if index == last {
                    command.push(b'"' as u16);
                }
                command.extend_from_slice(&arg[..arg.len() - 1]);
                if index == last {
                    command.push(b'"' as u16);
                }
                continue;
            }
            command.extend([b' ' as u16, b'"' as u16]);
            let mut slashes = 0;
            for &ch in &arg[..arg.len() - 1] {
                if ch == b'\\' as u16 {
                    slashes += 1;
                    continue;
                }
                command.extend(std::iter::repeat_n(
                    b'\\' as u16,
                    if ch == b'"' as u16 {
                        slashes * 2 + 1
                    } else {
                        slashes
                    },
                ));
                slashes = 0;
                command.push(ch);
            }
            command.extend(std::iter::repeat_n(b'\\' as u16, slashes * 2));
            command.push(b'"' as u16);
        }
        command.push(0);
        if command.len() > 32767 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "command line too long",
            ));
        }
        let mut entries = std::collections::BTreeMap::new();
        for (key, value) in env {
            let key = wide(key)?;
            let value = wide(value)?;
            if !valid_key(key[..key.len() - 1].iter().copied()) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "invalid environment key",
                ));
            }
            let normalized = key[..key.len() - 1]
                .iter()
                .map(|c| (*c as u8).to_ascii_uppercase())
                .collect::<Vec<_>>();
            let mut entry = key[..key.len() - 1].to_vec();
            entry.push(b'=' as u16);
            entry.extend_from_slice(&value);
            if entries.insert(normalized, entry).is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "duplicate environment key",
                ));
            }
        }
        let mut environment = entries.into_values().flatten().collect::<Vec<_>>();
        environment.push(0);
        if environment.len() == 1 {
            environment.push(0);
        }
        if environment.len() > 32767 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "environment too large",
            ));
        }
        // Recoverable hosts use a token-bound named Job. Short-lived protocol
        // children use an unnamed Job without adding to their environment.
        let token = env
            .iter()
            .find(|(key, _)| key == "PLUGNESS_PROCESS_GROUP_TOKEN")
            .and_then(|(_, v)| v.to_str());
        let job_name: Option<Vec<u16>> = token.map(|token| format!("Local\\Plugness-{token}")
            .encode_utf16().chain(Some(0)).collect());
        // SAFETY: optional valid NUL-terminated name; null creates an unnamed Job.
        let job = owned(unsafe { CreateJobObjectW(null(), job_name.as_ref().map_or(null(), |name| name.as_ptr())) })?;
        // SAFETY: Win32 POD limit structure permits zero initialization.
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: live job, initialized structure of exact documented size.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // Declared before the pipes, so it is released after their child ends close.
        let _shared = SPAWN.read().unwrap_or_else(|e| e.into_inner());
        let (stdin, input) = pipe(false)?;
        let (stdout, output) = pipe(true)?;
        let (stderr, error) = pipe(true)?;
        // Attribute values outlive the attribute list (declaration/drop order).
        let handles = [
            input.as_raw_handle(),
            output.as_raw_handle(),
            error.as_raw_handle(),
        ];
        let jobs = [job.as_raw_handle()];
        let mut attributes = Attributes::new(if container.is_some(){3}else{2})?;
        for (key, values) in [
            (PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles[..]),
            (PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs[..]),
        ] {
            // SAFETY: initialized list, live handle arrays held through deletion;
            // all inherited pipe handles are inheritable, job is deliberately not.
            if unsafe {
                UpdateProcThreadAttribute(
                    attributes.pointer(),
                    0,
                    key as usize,
                    values.as_ptr().cast(),
                    std::mem::size_of_val(values),
                    null_mut(),
                    null(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        let capabilities=container.as_ref().map(crate::app_container::Context::capabilities);
        if let Some(capabilities)=capabilities.as_ref(){
            // SAFETY: live initialized attribute list, SID owned by container and
            // zero-capability struct remain alive through process creation.
            if unsafe{UpdateProcThreadAttribute(attributes.pointer(),0,windows_sys::Win32::System::Threading::PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,(capabilities as *const windows_sys::Win32::Security::SECURITY_CAPABILITIES).cast(),size_of::<windows_sys::Win32::Security::SECURITY_CAPABILITIES>(),null_mut(),null())}==0{return Err(io::Error::last_os_error())}
        }
        // SAFETY: Win32 POD startup/process output structures allow zero init.
        let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = handles[0];
        startup.StartupInfo.hStdOutput = handles[1];
        startup.StartupInfo.hStdError = handles[2];
        startup.lpAttributeList = attributes.pointer();
        // SAFETY: Win32 POD output structure allows zero initialization.
        let mut information: PROCESS_INFORMATION = unsafe { zeroed() };
        // SAFETY: NUL-terminated UTF16 buffers remain live, mutable command line,
        // double-NUL env, exact startup size/attributes, and valid output pointer.
        // JOB_LIST makes assignment part of creation, before user code executes.
        if unsafe {
            CreateProcessW(
                executable.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                1,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                environment.as_ptr().cast(),
                cwd.as_ptr(),
                &startup.StartupInfo,
                &mut information,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let process = owned(information.hProcess)?;
        let _thread = owned(information.hThread)?;
        Ok(ContainedChild {
            recovery_token: String::new(),
            stdin: Some(stdin),
            stdout: Some(stdout),
            stderr: Some(stderr),
            inner: Child {
                job,
                process,
                pid: information.dwProcessId,
                status: None,
                container,
            },
        })
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use std::{
        os::{fd::OwnedFd, unix::process::CommandExt},
        process::{Command, Stdio},
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
        thread,
        time::Duration,
    };
    const MAX_CHILDREN: usize = 64;
    static CHILDREN: AtomicUsize = AtomicUsize::new(0);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            CHILDREN.fetch_sub(1, Ordering::AcqRel);
        }
    }
    struct Retired {
        child: std::process::Child,
        _permit: Arc<Permit>,
    }
    type Queue = Arc<Mutex<Vec<Retired>>>;
    static REAPER: Mutex<Option<Queue>> = Mutex::new(None);
    fn reaper() -> io::Result<Queue> {
        let mut slot = REAPER.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(queue) = slot.as_ref() {
            return Ok(queue.clone());
        }
        let queue: Queue = Arc::new(Mutex::new(Vec::with_capacity(MAX_CHILDREN)));
        let worker = queue.clone();
        // Start the sole bounded reaper before any contained child is created.
        // Failure therefore cannot strand an already-spawned child.
        thread::Builder::new()
            .name("plugness-process-reaper".into())
            .spawn(move || {
                loop {
                    thread::sleep(Duration::from_millis(20));
                    worker
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .retain_mut(|retired| match retired.child.try_wait() {
                            Ok(Some(_)) => false,
                            Err(e) if e.raw_os_error() == Some(libc::ECHILD) => false,
                            _ => true,
                        });
                }
            })?;
        *slot = Some(queue.clone());
        Ok(queue)
    }
    fn valid_signal_disposition(handler: usize, flags: i32) -> bool {
        handler == libc::SIG_DFL && flags & libc::SA_NOCLDWAIT == 0
    }
    fn require_owned_reaping() -> io::Result<()> {
        // SAFETY: sigaction is a C POD; query writes it, no signal mutation.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: null input requests observation only; output is writable.
        if unsafe { libc::sigaction(libc::SIGCHLD, std::ptr::null(), &mut action) } != 0 {
            return Err(io::Error::last_os_error());
        }
        if !valid_signal_disposition(action.sa_sigaction, action.sa_flags) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "exclusive child reaping requires default SIGCHLD",
            ));
        }
        Ok(())
    }
    pub(super) struct Child {
        pub(super) sandbox:Option<crate::bubblewrap::Context>,
        child: Option<std::process::Child>,
        pid: u32,
        stopped: bool,
        identity_lost: bool,
        reaped: Option<ExitStatus>,
        queue: Queue,
        permit: Arc<Permit>,
    }
    impl Child {
        pub(super) fn live_scope(&self)->io::Result<Option<(std::path::PathBuf,Vec<std::path::PathBuf>,crate::process_identity::Identity)>>{
            if self.stopped||self.identity_lost||self.reaped.is_some(){return Ok(None)}
            match &self.sandbox{Some(context)=>context.observe(self.pid),None=>Ok(None)}
        }
        pub fn id(&self) -> u32 {
            self.pid
        }
        fn observe_exit(&mut self) -> io::Result<bool> {
            if self.identity_lost {
                return Err(io::Error::from_raw_os_error(libc::ECHILD));
            }
            // SAFETY: siginfo_t permits zero initialization and waitid writes it.
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            // SAFETY: exact owned PID, writable output, WNOWAIT preserves the
            // leader identity until its process group has received termination.
            if unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.pid,
                    &mut info,
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            } != 0
            {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(libc::ECHILD) {
                    self.identity_lost = true;
                }
                return Err(error);
            }
            // SAFETY: waitid initialized SIGCHLD layout or left the zero PID.
            Ok(unsafe { info.si_pid() } != 0)
        }
        pub fn kill(&mut self) -> io::Result<()> {
            if self.identity_lost {
                return Err(io::Error::from_raw_os_error(libc::ECHILD));
            }
            if self.stopped || self.reaped.is_some() {
                return Ok(());
            }
            self.observe_exit()?;
            let pid = i32::try_from(self.pid).map_err(|_| io::Error::other("invalid child pid"))?;
            // SAFETY: owned unreaped group leader validated immediately above.
            // Caller contract forbids external/global reapers or SIGCHLD changes
            // while handles exist. We never signal after ownership loss/reaping.
            if unsafe { libc::kill(-pid, libc::SIGKILL) } != 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(libc::ESRCH) {
                    return Err(error);
                }
            }
            self.stopped = true;
            Ok(())
        }
        pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            if let Some(status) = self.reaped {
                return Ok(Some(status));
            }
            if !self.observe_exit()? {
                return Ok(None);
            }
            self.kill()?;
            let status = self
                .child
                .as_mut()
                .ok_or_else(|| io::Error::other("missing child ownership"))?
                .try_wait();
            match status {
                Ok(value) => {
                    self.reaped = value;
                    Ok(value)
                }
                Err(error) => {
                    if error.raw_os_error() == Some(libc::ECHILD) {
                        self.identity_lost = true;
                    }
                    Err(error)
                }
            }
        }
    }
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.kill();
            if let Some(mut child) = self.child.take() {
                match child.try_wait() {
                    Ok(Some(_)) => (),
                    Err(e) if e.raw_os_error() == Some(libc::ECHILD) => (),
                    _ => {
                        // Queue capacity was reserved before process creation; <=64
                        // permits cover owned and retired children combined. No wait or
                        // per-drop thread creation occurs here, and no child is lost.
                        self.queue
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push(Retired {
                                child,
                                _permit: self.permit.clone(),
                            });
                    }
                }
            }
        }
    }
    pub(super) fn spawn(
        program: &Path,
        args: &[OsString],
        cwd: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        require_owned_reaping()?;
        let queue = reaper()?;
        CHILDREN
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |n| {
                (n < MAX_CHILDREN).then_some(n + 1)
            })
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "process reaper capacity exhausted",
                )
            })?;
        let permit = Arc::new(Permit);
        let child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(env.iter().map(|(k, v)| (k, v)))
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Establish the cleanup owner immediately, before extracting pipe ends.
        let pid = child.id();
        let mut inner = Child {
            sandbox:None,
            child: Some(child),
            pid,
            stopped: false,
            identity_lost: false,
            reaped: None,
            queue,
            permit,
        };
        let child = inner
            .child
            .as_mut()
            .ok_or_else(|| io::Error::other("missing child ownership"))?;
        let stdin = File::from(OwnedFd::from(
            child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("missing stdin"))?,
        ));
        let stdout = File::from(OwnedFd::from(
            child
                .stdout
                .take()
                .ok_or_else(|| io::Error::other("missing stdout"))?,
        ));
        let stderr = File::from(OwnedFd::from(
            child
                .stderr
                .take()
                .ok_or_else(|| io::Error::other("missing stderr"))?,
        ));
        Ok(ContainedChild {
            recovery_token: String::new(),
            stdin: Some(stdin),
            stdout: Some(stdout),
            stderr: Some(stderr),
            inner,
        })
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn default_signal_required_and_no_automatic_reaping() {
            assert!(valid_signal_disposition(libc::SIG_DFL, 0));
            assert!(!valid_signal_disposition(libc::SIG_IGN, 0));
            assert!(!valid_signal_disposition(libc::SIG_DFL, libc::SA_NOCLDWAIT));
        }
        #[test]
        fn external_reap_marks_identity_lost_and_forbids_group_signal() {
            let mut process = spawn(Path::new("/bin/cat"), &[], Path::new("/tmp"), &[]).unwrap();
            let child = process.inner.child.as_mut().unwrap();
            child.kill().unwrap();
            child.wait().unwrap();
            assert_eq!(
                process.try_wait().unwrap_err().raw_os_error(),
                Some(libc::ECHILD)
            );
            assert!(process.inner.identity_lost);
            assert_eq!(
                process.kill().unwrap_err().raw_os_error(),
                Some(libc::ECHILD)
            );
        }
        #[test]
        fn drop_transfers_unreaped_child_to_bounded_reaper() {
            let process = spawn(Path::new("/bin/cat"), &[], Path::new("/tmp"), &[]).unwrap();
            let pid = process.id();
            drop(process);
            let end = std::time::Instant::now() + Duration::from_secs(3);
            while Path::new(&format!("/proc/{pid}")).exists() {
                assert!(std::time::Instant::now() < end);
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
mod native {
    use super::*;
    pub(super) struct Child;
    fn unsupported<T>() -> io::Result<T> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "process containment unsupported",
        ))
    }
    impl Child {
        pub fn id(&self) -> u32 {
            0
        }
        pub fn kill(&mut self) -> io::Result<()> {
            unsupported()
        }
        pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
            unsupported()
        }
    }
    pub(super) fn spawn(
        _: &Path,
        _: &[OsString],
        _: &Path,
        _: &[(OsString, OsString)],
    ) -> io::Result<ContainedChild> {
        unsupported()
    }
}
