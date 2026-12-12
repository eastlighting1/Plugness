//! Windows-only lowbox execution grants. No network capabilities are assigned.
//! Journals precede ACL mutation and survive process kill for startup recovery.
use std::{fs::{self,File},io::{self,Read,Write},path::{Path,PathBuf},ptr::{null,null_mut},os::windows::{ffi::{OsStrExt,OsStringExt},io::{AsRawHandle,FromRawHandle}}};
use windows_sys::Win32::{Foundation::{LocalFree,INVALID_HANDLE_VALUE},Security::{self,Authorization::*,Isolation::*},Storage::FileSystem::*};
use serde_json::{Value,json};
fn bad()->io::Error{io::Error::other("AppContainer security boundary unavailable")}
fn stage(label:&'static str,error:io::Error)->io::Error{io::Error::new(error.kind(),format!("AppContainer {label}: os={:?}; {error}",error.raw_os_error()))}
fn require_no_loopback_exemption(sid:Security::PSID)->io::Result<()>{
    use windows_sys::Win32::{NetworkManagement::WindowsFirewall::NetworkIsolationGetAppContainerConfig,System::Memory::{GetProcessHeap,HeapFree}};
    let mut count=0;let mut entries=null_mut();
    // SAFETY: OS-owned result allocation and count output; freed below according
    // to the documented FreeAppContainerConfig procedure.
    win(unsafe{NetworkIsolationGetAppContainerConfig(&mut count,&mut entries)})?;
    if count>0&&entries.is_null(){return Err(bad())}
    let mut exempt=false;
    // SAFETY: successful API returned exactly count initialized SID entries.
    unsafe{
        let heap=GetProcessHeap();
        for index in 0..count as usize{
            let entry=&*entries.add(index);
            if !entry.Sid.is_null(){exempt|=Security::EqualSid(entry.Sid,sid)!=0;HeapFree(heap,0,entry.Sid);}
        }
        if !entries.is_null(){HeapFree(heap,0,entries.cast());}
    }
    if exempt{Err(bad())}else{Ok(())}
}
fn wide(s:&std::ffi::OsStr)->io::Result<Vec<u16>>{let mut v:Vec<_>=s.encode_wide().collect();if v.contains(&0){return Err(bad())}v.push(0);Ok(v)}
fn win(code:u32)->io::Result<()>{if code==0{Ok(())}else{Err(io::Error::from_raw_os_error(code as i32))}}
fn hex(v:&[u8])->String{v.iter().map(|b|format!("{b:02x}")).collect()}
fn unhex(v:&str)->io::Result<Vec<u8>>{if v.len()%2!=0||v.len()>131072{return Err(bad())}(0..v.len()).step_by(2).map(|i|u8::from_str_radix(&v[i..i+2],16).map_err(|_|bad())).collect()}
fn open(path:&Path)->io::Result<File>{
    let _parent=crate::DirectoryBinding::open(path.parent().ok_or_else(bad)?)?;
    let name=wide(path.as_os_str())?;
    // SAFETY: terminated path, no reparse traversal; owned successful handle below.
    let h=unsafe{CreateFileW(name.as_ptr(),READ_CONTROL|WRITE_DAC|FILE_READ_ATTRIBUTES,FILE_SHARE_READ|FILE_SHARE_WRITE,null(),OPEN_EXISTING,FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_REPARSE_POINT,null_mut())};
    if h==INVALID_HANDLE_VALUE{return Err(io::Error::last_os_error())}
    // SAFETY: newly-created handle is transferred exactly once.
    let file=unsafe{File::from_raw_handle(h)};let info=identity(&file)?;
    if info.0 & FILE_ATTRIBUTE_REPARSE_POINT!=0{return Err(bad())}Ok(file)
}
fn identity(f:&File)->io::Result<(u32,u32,u32,u32)>{
    // SAFETY: POD initialized before OS fills it; live file handle.
    let mut info:BY_HANDLE_FILE_INFORMATION=unsafe{std::mem::zeroed()};
    if unsafe{GetFileInformationByHandle(f.as_raw_handle(),&mut info)}==0{return Err(io::Error::last_os_error())}
    if info.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY==0&&info.nNumberOfLinks>1{return Err(bad())}
    Ok((info.dwFileAttributes,info.dwVolumeSerialNumber,info.nFileIndexHigh,info.nFileIndexLow))
}
fn descriptor(f:&File)->io::Result<Vec<u8>>{
    let mut sd=null_mut();
    // SAFETY: live handle and one valid output pointer; returned block LocalFree-owned.
    win(unsafe{GetSecurityInfo(f.as_raw_handle(),SE_FILE_OBJECT,Security::DACL_SECURITY_INFORMATION,null_mut(),null_mut(),null_mut(),null_mut(),&mut sd)})?;
    // SAFETY: successful API allocated a self-relative descriptor of the reported length.
    let n=unsafe{Security::GetSecurityDescriptorLength(sd)} as usize;
    if n==0||n>65536{unsafe{LocalFree(sd)};return Err(bad())}
    let bytes=unsafe{std::slice::from_raw_parts(sd.cast::<u8>(),n)}.to_vec();
    // SAFETY: releases the allocation returned above.
    unsafe{LocalFree(sd)};Ok(bytes)
}
fn restore(f:&File,bytes:&[u8])->io::Result<()>{
    // Copy to aligned storage before passing a persisted descriptor to Windows.
    let mut words=vec![0usize;bytes.len().div_ceil(std::mem::size_of::<usize>())];
    // SAFETY: allocation covers byte count; regions do not overlap.
    unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),words.as_mut_ptr().cast(),bytes.len())};
    let sd=words.as_mut_ptr().cast();let mut present=0;let mut defaulted=0;let mut acl=null_mut();let mut control=0;let mut revision=0;
    // SAFETY: aligned bounded descriptor; validity checked before field access.
    if unsafe{Security::IsValidSecurityDescriptor(sd)}==0||unsafe{Security::GetSecurityDescriptorDacl(sd,&mut present,&mut acl,&mut defaulted)}==0||present==0||unsafe{Security::GetSecurityDescriptorControl(sd,&mut control,&mut revision)}==0{return Err(bad())}
    let flags=Security::DACL_SECURITY_INFORMATION|if control&Security::SE_DACL_PROTECTED!=0{Security::PROTECTED_DACL_SECURITY_INFORMATION}else{Security::UNPROTECTED_DACL_SECURITY_INFORMATION};
    // SAFETY: descriptor allocation and ACL remain live, exact original protection restored.
    win(unsafe{SetSecurityInfo(f.as_raw_handle(),SE_FILE_OBJECT,flags,null_mut(),null_mut(),acl,null())})
}
fn acl(f:&File,sid:Security::PSID,mask:u32,mode:ACCESS_MODE,inherit:u32)->io::Result<()>{
    let mut old=null_mut();let mut sd=null_mut();
    // SAFETY: live handle; output pointers allocated by Windows.
    win(unsafe{GetSecurityInfo(f.as_raw_handle(),SE_FILE_OBJECT,Security::DACL_SECURITY_INFORMATION,null_mut(),null_mut(),&mut old,null_mut(),&mut sd)})?;
    let entry=EXPLICIT_ACCESS_W{grfAccessPermissions:mask,grfAccessMode:mode,grfInheritance:inherit,Trustee:TRUSTEE_W{pMultipleTrustee:null_mut(),MultipleTrusteeOperation:NO_MULTIPLE_TRUSTEE,TrusteeForm:TRUSTEE_IS_SID,TrusteeType:TRUSTEE_IS_UNKNOWN,ptstrName:sid.cast()}};let mut new=null_mut();
    // SAFETY: live SID/descriptor, one explicit entry; returned ACL is separately LocalFree-owned.
    let result=win(unsafe{SetEntriesInAclW(1,&entry,old,&mut new)}).and_then(|_|win(unsafe{SetSecurityInfo(f.as_raw_handle(),SE_FILE_OBJECT,Security::DACL_SECURITY_INFORMATION,null_mut(),null_mut(),new,null())}));
    // SAFETY: allocations came from the preceding Win32 APIs; LocalFree accepts null.
    unsafe{LocalFree(new.cast());LocalFree(sd)};result
}
fn system_runtime(program:&Path)->io::Result<bool>{
    let mut buffer=vec![0u16;32768];
    // SAFETY: writable UTF16 buffer with exact count; no environment-selected root.
    let length=unsafe{windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW(buffer.as_mut_ptr(),buffer.len() as u32)} as usize;
    if length==0||length>=buffer.len(){return Err(bad())}
    let root=PathBuf::from(std::ffi::OsString::from_wide(&buffer[..length]));crate::path_within(program,&root)
}
fn walk(root:&Path)->io::Result<Vec<PathBuf>>{
    let mut out=vec![root.to_owned()];let mut index=0;
    while index<out.len(){if out.len()>10000{return Err(bad())}let p=&out[index];let m=fs::symlink_metadata(p)?;if m.file_type().is_symlink(){return Err(bad())}if m.is_dir(){let _bound=crate::DirectoryBinding::open(p)?;let mut children=fs::read_dir(p)?.map(|r|r.map(|e|e.path())).collect::<io::Result<Vec<_>>>()?;children.sort();out.extend(children);}index+=1;}Ok(out)
}
pub struct Context{profile:Vec<u16>,sid:Security::PSID,journal:PathBuf,document:Value,finished:bool}
// SAFETY: the SID is an exclusively owned immutable Windows allocation; moving
// its owner between threads does not change its address or transfer aliases.
unsafe impl Send for Context {}
impl Context{
    pub fn new(journal_root:&Path,workcell:&Path,writable:&[PathBuf],program:&Path)->io::Result<Self>{
        Self::new_with_readonly(journal_root,workcell,writable,program,&[])
    }
    /// Exact additional executable/data files needed by a trusted launcher.
    /// Directories and reparse paths are rejected; no ancestor receives grants.
    pub fn new_with_readonly(journal_root:&Path,workcell:&Path,writable:&[PathBuf],program:&Path,readonly_files:&[PathBuf])->io::Result<Self>{
        Self::new_with_runtime(journal_root,workcell,writable,program,readonly_files,&[])
    }
    /// Installation-pinned interpreter dependencies. Additional directories are
    /// read/list-only, non-inheriting and confined to the executable directory;
    /// files are separately granted. The caller verifies every file digest.
    pub fn new_with_runtime(journal_root:&Path,workcell:&Path,writable:&[PathBuf],program:&Path,readonly_files:&[PathBuf],readonly_directories:&[PathBuf])->io::Result<Self>{
        let root=crate::DirectoryBinding::open(workcell).map_err(|e|stage("workcell binding",e))?;let mut write=Vec::new();
        for p in writable{let bound=crate::DirectoryBinding::open(p)?;if !crate::path_within(bound.path(),root.path())?{return Err(bad())}write.push(bound.path().to_owned());}
        let private=if journal_root.exists(){crate::PrivateDirectory::open(journal_root).map_err(|e|stage("journal open",e))?}else{crate::PrivateDirectory::create(journal_root).map_err(|e|stage("journal create",e))?};
        let mut entropy=[0u8;24];getrandom::fill(&mut entropy).map_err(io::Error::other)?;let name=format!("Plugness.Check.{}",hex(&entropy));let profile=wide(name.as_ref())?;
        let creator=crate::process_identity::capture(std::process::id())?.ok_or_else(bad)?;
        let mut paths=walk(root.path())?;if !paths.iter().any(|p|p==program)&&!system_runtime(program)?{paths.push(program.to_owned());}
        if readonly_files.len()>128{return Err(bad())}
        for path in readonly_files {
            if !path.is_absolute(){return Err(bad())}
            let file=open(path).map_err(|e|stage("runtime file",e))?;if identity(&file)?.0&FILE_ATTRIBUTE_DIRECTORY!=0{return Err(bad())}
            if !paths.contains(path)&&!system_runtime(path)?{paths.push(path.clone());}
        }
        if readonly_directories.len()>128{return Err(bad())}
        let runtime_root=crate::DirectoryBinding::open(program.parent().ok_or_else(bad)?)?;
        for path in readonly_directories {
            let directory=crate::DirectoryBinding::open(path)?;
            if !crate::path_within(directory.path(),runtime_root.path())?{return Err(bad())}
            let canonical=directory.path().to_owned();
            if !paths.contains(&canonical){paths.push(canonical);}
        }
        let mut entries=Vec::new();for path in paths{let f=open(&path).map_err(|e|stage("ACL target",e))?;let id=identity(&f)?;entries.push(json!({"path":path,"volume":id.1,"high":id.2,"low":id.3,"original":hex(&descriptor(&f)?)}));}
        let document=json!({"schema":1,"profile":name,"creator_pid":creator.pid,"creator_birth":creator.birth,"root":root.path(),"writable_roots":write,"entries":entries});
        let filename=format!("{}.json",hex(&entropy));let journal=journal_root.join(&filename);let mut file=private.create_file(&filename)?;file.write_all(&serde_json::to_vec(&document).map_err(io::Error::other)?)?;file.sync_all()?;
        let mut sid=null_mut();
        // SAFETY: unique terminated name, no capabilities; newly allocated SID is owned below.
        let profile_result=unsafe{CreateAppContainerProfile(profile.as_ptr(),profile.as_ptr(),profile.as_ptr(),null(),0,&mut sid)};
        if profile_result<0{return Err(io::Error::other(format!("AppContainer profile creation HRESULT={profile_result:#x}")))}
        let mut ctx=Self{profile,sid,journal,document,finished:false};
        // New lowbox outputs must retain their supervising user's access.
        // Original private root ACEs need not be inheritable; these scoped
        // additions are restored from the journal after the child exits.
        let owner_text=wide(crate::windows::current_sid()?.as_ref())?;
        let mut owner_sid=null_mut();
        // SAFETY: terminated current-token SID, owned LocalFree output.
        if unsafe{ConvertStringSidToSidW(owner_text.as_ptr(),&mut owner_sid)}==0{return Err(io::Error::last_os_error())}
        struct SidAllocation(Security::PSID);
        impl Drop for SidAllocation {fn drop(&mut self){
            // SAFETY: owns the ConvertStringSidToSidW allocation.
            unsafe{LocalFree(self.0)};
        }}
        let owner_sid=SidAllocation(owner_sid);
        let result=(||{for path in &write{acl(&open(path)?,owner_sid.0,FILE_ALL_ACCESS,GRANT_ACCESS,Security::OBJECT_INHERIT_ACE|Security::CONTAINER_INHERIT_ACE)?;}
        for entry in ctx.document["entries"].as_array().ok_or_else(bad)?{let path=Path::new(entry["path"].as_str().ok_or_else(bad)?);let f=open(path)?;let mut rights=FILE_GENERIC_READ|FILE_GENERIC_EXECUTE;let is_writable=write.iter().any(|p|crate::path_within(path,p).unwrap_or(false));if is_writable{rights|=FILE_GENERIC_WRITE|DELETE;}
            let inherit=if fs::metadata(path)?.is_dir()&&crate::path_within(path,root.path())?{Security::OBJECT_INHERIT_ACE|Security::CONTAINER_INHERIT_ACE}else{0};acl(&f,ctx.sid,rights,GRANT_ACCESS,inherit)?;}
            Ok(())})();
        if let Err(e)=result{let _=ctx.finish();return Err(stage("ACL grant",e))}
        // Applied ACL observations are deliberately memory-only. Recovery uses
        // original journal descriptors; it cannot mint a new active lease.
        for entry in ctx.document["entries"].as_array_mut().ok_or_else(bad)? {
            let path=PathBuf::from(entry["path"].as_str().ok_or_else(bad)?);
            entry["applied"]=json!(hex(&descriptor(&open(&path)?)?));
        }
        Ok(ctx)
    }
    pub(crate) fn live_scope(&self,process:windows_sys::Win32::Foundation::HANDLE)->io::Result<(PathBuf,Vec<PathBuf>)>{
        use std::os::windows::io::OwnedHandle;
        if self.finished||self.sid.is_null(){return Err(bad())}
        let mut token=null_mut();
        // SAFETY: caller retains the native child handle; output is owned below.
        if unsafe{windows_sys::Win32::System::Threading::OpenProcessToken(process,Security::TOKEN_QUERY,&mut token)}==0{return Err(io::Error::last_os_error())}
        // SAFETY: OpenProcessToken returned a newly owned successful handle.
        let token=unsafe{OwnedHandle::from_raw_handle(token)};
        let query=|class:Security::TOKEN_INFORMATION_CLASS|->io::Result<Vec<usize>>{
            let mut size=0;
            // SAFETY: documented size query on a live token handle.
            unsafe{Security::GetTokenInformation(token.as_raw_handle(),class,null_mut(),0,&mut size)};
            if size==0||size>65536{return Err(bad())}
            let mut data=vec![0usize;(size as usize).div_ceil(std::mem::size_of::<usize>())];
            // SAFETY: aligned initialized allocation covers the requested size.
            if unsafe{Security::GetTokenInformation(token.as_raw_handle(),class,data.as_mut_ptr().cast(),size,&mut size)}==0{return Err(io::Error::last_os_error())}Ok(data)
        };
        let container=query(Security::TokenIsAppContainer)?;
        // SAFETY: TokenIsAppContainer has a DWORD result in aligned storage.
        if unsafe{*(container.as_ptr().cast::<u32>())}!=1{return Err(bad())}
        let info=query(Security::TokenAppContainerSid)?;
        // SAFETY: the OS wrote a TOKEN_APPCONTAINER_INFORMATION, buffer remains live.
        let actual=unsafe{&*info.as_ptr().cast::<Security::TOKEN_APPCONTAINER_INFORMATION>()};
        // SAFETY: both SID pointers are owned live OS allocations.
        if actual.TokenAppContainer.is_null()||unsafe{Security::EqualSid(actual.TokenAppContainer,self.sid)}==0{return Err(bad())}
        let caps=query(Security::TokenCapabilities)?;
        // SAFETY: TOKEN_GROUPS begins with DWORD GroupCount; no entry is read.
        if unsafe{*(caps.as_ptr().cast::<u32>())}!=0{return Err(bad())}
        require_no_loopback_exemption(self.sid)?;
        let root=PathBuf::from(self.document["root"].as_str().ok_or_else(bad)?);
        let _bound=crate::DirectoryBinding::open(&root)?;
        let writable=self.document["writable_roots"].as_array().ok_or_else(bad)?.iter().map(|v|{
            let p=PathBuf::from(v.as_str().ok_or_else(bad)?);let bound=crate::DirectoryBinding::open(&p)?;
            if !crate::path_within(bound.path(),&root)?{return Err(bad())}Ok(p)
        }).collect::<io::Result<Vec<_>>>()?;
        for entry in self.document["entries"].as_array().ok_or_else(bad)? {
            let path=Path::new(entry["path"].as_str().ok_or_else(bad)?);
            // Legitimate writes may replace or remove descendants. Their grant
            // roots remain pinned; readonly entries must retain exact identity.
            if writable.iter().any(|p|path!=p&&path.starts_with(p)){continue}
            let f=open(path)?;
            let id=identity(&f)?;
            if json!(id.1)!=entry["volume"]||json!(id.2)!=entry["high"]||json!(id.3)!=entry["low"]
                ||descriptor(&f)?!=unhex(entry["applied"].as_str().ok_or_else(bad)?)?{return Err(bad())}
        }
        Ok((root,writable))
    }
    pub(crate) fn capabilities(&self)->Security::SECURITY_CAPABILITIES{Security::SECURITY_CAPABILITIES{AppContainerSid:self.sid,Capabilities:null_mut(),CapabilityCount:0,Reserved:0}}
    pub fn finish(&mut self)->io::Result<()>{
        if self.finished{return Ok(())}
        // Strip inherited grants from newly created outputs before restoring the
        // original ACL of every pre-existing file, using pinned file identities.
        let root=Path::new(self.document["root"].as_str().ok_or_else(bad)?);
        for p in walk(root)?.into_iter().rev(){let f=open(&p)?;acl(&f,self.sid,0,REVOKE_ACCESS,0)?;
            let id=identity(&f)?;let original=self.document["entries"].as_array().ok_or_else(bad)?.iter().any(|entry|entry["path"]==json!(p)&&entry["volume"]==json!(id.1)&&entry["high"]==json!(id.2)&&entry["low"]==json!(id.3));
            let writable=self.document["writable_roots"].as_array().ok_or_else(bad)?.iter().filter_map(Value::as_str).any(|w|p.starts_with(w));
            if !original && writable {
                // Root restoration removes temporary inherited grants. Retain
                // the supervising user's access explicitly on new outputs.
                let owner_text=wide(crate::windows::current_sid()?.as_ref())?;let mut owner_sid=null_mut();
                // SAFETY: terminated token SID; release the returned allocation.
                if unsafe{ConvertStringSidToSidW(owner_text.as_ptr(),&mut owner_sid)}==0{return Err(io::Error::last_os_error())}
                let result=acl(&f,owner_sid,FILE_ALL_ACCESS,GRANT_ACCESS,0);
                // SAFETY: owned ConvertStringSidToSidW allocation.
                unsafe{LocalFree(owner_sid)};result?;
            }
        }
        for entry in self.document["entries"].as_array().ok_or_else(bad)?.iter().rev(){
            let p=Path::new(entry["path"].as_str().ok_or_else(bad)?);
            let f=match open(p){Ok(f)=>f,Err(e)if e.kind()==io::ErrorKind::NotFound=>continue,Err(e)=>return Err(e)};
            let id=identity(&f)?;
            if json!(id.1)!=entry["volume"]||json!(id.2)!=entry["high"]||json!(id.3)!=entry["low"]{
                let replaced_writable=self.document["writable_roots"].as_array().into_iter().flatten()
                    .filter_map(Value::as_str).map(Path::new).any(|w|p!=w&&p.starts_with(w));
                // The preceding walk revoked this SID from the replacement.
                // Never apply an old object's descriptor to a new file object.
                if replaced_writable{continue}return Err(bad());
            }
            restore(&f,&unhex(entry["original"].as_str().ok_or_else(bad)?)?)?;
        }
        // SAFETY: no live child remains when normal runner calls finish; recovery
        // additionally checks that the creating process identity is absent.
        let removed=unsafe{DeleteAppContainerProfile(self.profile.as_ptr())};if removed<0&&removed!=0x80070002u32 as i32{return Err(bad())}
        fs::remove_file(&self.journal)?;self.finished=true;Ok(())
    }
}
impl Drop for Context{fn drop(&mut self){let _=self.finish();if !self.sid.is_null(){// SAFETY: SID is owned from Create/DeriveAppContainerSid.
unsafe{Security::FreeSid(self.sid)};self.sid=null_mut();}}}
pub fn recover(journal_root:&Path)->io::Result<()>{
    if !journal_root.exists(){return Ok(())}let private=crate::PrivateDirectory::open(journal_root)?;
    for entry in fs::read_dir(journal_root)?{let path=entry?.path();let name=path.file_name().and_then(|n|n.to_str()).ok_or_else(bad)?;if !name.ends_with(".json"){return Err(bad())}
        let mut file=private.open_file(name)?;if file.metadata()?.len()>16*1024*1024{return Err(bad())}let mut bytes=Vec::new();file.read_to_end(&mut bytes)?;let value:Value=serde_json::from_slice(&bytes).map_err(io::Error::other)?;drop(file);
        if value["schema"]!=1{return Err(bad())}let pid=u32::try_from(value["creator_pid"].as_u64().ok_or_else(bad)?).map_err(|_|bad())?;
        if crate::process_identity::capture(pid)?.is_some_and(|p|p.birth==value["creator_birth"].as_str().unwrap_or("")){return Err(io::Error::new(io::ErrorKind::WouldBlock,"AppContainer owner still alive"))}
        let profile=wide(value["profile"].as_str().ok_or_else(bad)?.as_ref())?;let mut sid=null_mut();
        // SAFETY: terminated profile name; output SID is owned by Context.
        if unsafe{DeriveAppContainerSidFromAppContainerName(profile.as_ptr(),&mut sid)}<0{return Err(bad())}
        let mut context=Context{profile,sid,journal:path,document:value,finished:false};context.finish()?;
    }Ok(())
}

#[cfg(feature="test-fixtures")]
pub fn acl_snapshot(path:&Path)->io::Result<Vec<u8>>{
    let file=open(path)?;let mut sd=null_mut();let mut owner=null_mut();let mut group=null_mut();let mut dacl=null_mut();
    // SAFETY: live file, initialized output pointers; descriptor freed below.
    win(unsafe{GetSecurityInfo(file.as_raw_handle(),SE_FILE_OBJECT,Security::OWNER_SECURITY_INFORMATION|Security::GROUP_SECURITY_INFORMATION|Security::DACL_SECURITY_INFORMATION,&mut owner,&mut group,&mut dacl,null_mut(),&mut sd)})?;
    let mut control=0;let mut revision=0;
    // Compare exact owner, group, DACL and protection, excluding irrelevant
    // self-relative offsets and Windows auto-inheritance bookkeeping bits.
    // SAFETY: successful query owns a valid descriptor, SID and ACL buffers.
    let value=unsafe{
        Security::GetSecurityDescriptorControl(sd,&mut control,&mut revision);
        let mut value=(control & Security::SE_DACL_PROTECTED).to_le_bytes().to_vec();
        for sid in [owner,group]{if sid.is_null(){value.extend(0u32.to_le_bytes());}else{let size=Security::GetLengthSid(sid);value.extend(size.to_le_bytes());value.extend_from_slice(std::slice::from_raw_parts(sid.cast::<u8>(),size as usize));}}
        if dacl.is_null(){value.push(0);}else{value.push(1);value.extend_from_slice(std::slice::from_raw_parts(dacl.cast::<u8>(),(*dacl).AclSize as usize));}
        value
    };
    // SAFETY: releases GetSecurityInfo allocation after copying all data.
    unsafe{LocalFree(sd)};Ok(value)
}

/// Obtain the OS profile location required by CreateProcess for a lowbox. Do
/// not inherit arbitrary parent environment variables into the sandbox.
pub(crate) fn local_app_data() -> io::Result<std::ffi::OsString> {
    use windows_sys::Win32::{UI::Shell::{SHGetKnownFolderPath,FOLDERID_LocalAppData},System::Com::CoTaskMemFree};
    let mut path=null_mut();
    // SAFETY: constant known-folder ID, current user token, owned output buffer.
    let result=unsafe{SHGetKnownFolderPath(&FOLDERID_LocalAppData,0,null_mut(),&mut path)};
    if result<0{return Err(io::Error::from_raw_os_error(result & 0xffff))}
    if path.is_null(){return Err(bad())}
    let mut length=0;
    // SAFETY: a successful known-folder query returns a NUL-terminated buffer.
    while unsafe{*path.add(length)}!=0{length+=1;}
    // SAFETY: length was measured within the live NUL-terminated OS allocation.
    let value=std::ffi::OsString::from_wide(unsafe{std::slice::from_raw_parts(path,length)});
    // SAFETY: releases the allocation returned by SHGetKnownFolderPath.
    unsafe{CoTaskMemFree(path.cast())};
    Ok(value)
}
