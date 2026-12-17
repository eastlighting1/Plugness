//! Windows AppContainer filesystem grants and network-capability-free execution.
//! ACL restoration is tied to child Job cleanup; durable journals are recovered
//! by R0 before another Check can start.
use super::{Sandbox,ContainedChild};
use std::{path::{Path,PathBuf},ffi::OsString,io};
pub struct AppContainer{project:PathBuf,workcell:PathBuf,writable:Vec<PathBuf>,runtime_files:Vec<PathBuf>,runtime_directories:Vec<PathBuf>}
fn journal_root(project:&Path)->io::Result<PathBuf>{
    let project=plugness_platform::DirectoryBinding::open(project)?;
    #[cfg(windows)]{
        use std::os::windows::ffi::{OsStrExt,OsStringExt};
        let wide:Vec<u16>=project.path().as_os_str().encode_wide().collect();
        let plain=wide.strip_prefix(&[92,92,63,92]).unwrap_or(&wide);
        if plain.len()<3||plain[1]!=58||plain[2]!=92||!matches!(plain[0],65..=90|97..=122){return Err(io::Error::other("check journal local drive required"))}
        return Ok(PathBuf::from(std::ffi::OsString::from_wide(plain)).join(".plugness/state/check-sandboxes"));
    }
    #[cfg(not(windows))]{Ok(project.path().join(".plugness/state/check-sandboxes"))}
}
impl AppContainer{
    pub fn new(project:&Path,workcell:&Path,writable:&[plugness_types::ProjectPath])->io::Result<Self>{
        Self::new_with_runtime(project,workcell,writable,&[],&[])
    }
    pub fn new_with_runtime(project:&Path,workcell:&Path,writable:&[plugness_types::ProjectPath],runtime_files:&[PathBuf],runtime_directories:&[PathBuf])->io::Result<Self>{
        if !cfg!(windows){return Err(io::Error::new(io::ErrorKind::Unsupported,"AppContainer requires Windows"))}
        let root=plugness_platform::DirectoryBinding::open(workcell)?;let mut paths=Vec::new();
        for p in writable{let path=if p.as_str()=="."{root.path().to_owned()}else{root.path().join(p.as_str())};if !plugness_platform::path_within(&path,root.path())?{return Err(io::Error::other("check writable root escaped"))}paths.push(path);}
        Ok(Self{project:project.to_owned(),workcell:root.path().to_owned(),writable:paths,runtime_files:runtime_files.to_vec(),runtime_directories:runtime_directories.to_vec()})
    }
}
impl Sandbox for AppContainer{
    fn spawn(&mut self,program:&Path,args:&[OsString],cwd:&Path,env:&[(OsString,OsString)])->io::Result<ContainedChild>{
        let plain=crate::agent_auth::native_path;if !plugness_platform::path_within(plain(cwd),plain(&self.workcell))?{return Err(io::Error::other("check cwd escaped"))}
        #[cfg(windows)]{
            let runtime_root=program.parent().ok_or_else(||io::Error::other("check runtime parent unavailable"))?;
            let files=self.runtime_files.iter().filter(|path|plugness_platform::path_within(path,runtime_root).unwrap_or(false)).cloned().collect::<Vec<_>>();
            let directories=self.runtime_directories.iter().filter(|path|plugness_platform::path_within(path,runtime_root).unwrap_or(false)).cloned().collect::<Vec<_>>();
            let context=plugness_platform::app_container::Context::new_with_runtime(&journal_root(&self.project)?,&self.workcell,&self.writable,program,&files,&directories).inspect_err(|error|{
                #[cfg(test)] eprintln!("check AppContainer context: kind={:?}, os={:?}, detail={error}",error.kind(),error.raw_os_error());
                #[cfg(not(test))] let _=error;
            })?;
            ContainedChild::spawn_appcontainer(program,args,cwd,env,context).inspect_err(|error|{
                #[cfg(test)] eprintln!("check AppContainer process: kind={:?}, os={:?}, detail={error}",error.kind(),error.raw_os_error());
                #[cfg(not(test))] let _=error;
            })
        }
        #[cfg(not(windows))]{let _=(program,args,env);Err(io::Error::new(io::ErrorKind::Unsupported,"AppContainer requires Windows"))}
    }
}
pub fn recover(project:&Path)->io::Result<()>{
    #[cfg(windows)]{
        let journals=journal_root(project)?;
        // A copied project has inherited permissions here. Tighten only the
        // directory: a copied journal names the original workcell and is refused.
        if journals.exists(){crate::private_state::directory(project,".plugness/state/check-sandboxes")?;}
        plugness_platform::app_container::recover(&journals)
    }
    #[cfg(not(windows))]{let _=project;Ok(())}
}
