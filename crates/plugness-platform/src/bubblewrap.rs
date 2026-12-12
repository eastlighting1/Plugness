//! Owned Linux mount/network namespace proof. Construction is not evidence;
//! each observation re-reads the running payload's kernel namespace and mounts.
use std::{collections::{BTreeSet,BTreeMap},ffi::OsString,fs::{self,File},io::{self,Read},os::unix::fs::MetadataExt,path::{Path,PathBuf}};
use sha2::{Digest,Sha256};
fn bad()->io::Error{io::Error::other("sandbox observation unavailable or changed")}
fn hash(file:&mut File)->io::Result<String>{let mut h=Sha256::new();let mut total=0;let mut b=[0;65536];loop{let n=file.read(&mut b)?;if n==0{break}total+=n;if total>64*1024*1024{return Err(bad())}h.update(&b[..n]);}Ok(format!("{:x}",h.finalize()))}
fn identity(path:&Path)->io::Result<(u64,u64)>{let m=fs::metadata(path)?;Ok((m.dev(),m.ino()))}
fn bounded(path:&Path,max:usize)->io::Result<String>{let mut s=String::new();File::open(path)?.take(max as u64+1).read_to_string(&mut s)?;if s.len()>max{return Err(bad())}Ok(s)}
fn decode(s:&str)->io::Result<PathBuf>{let b=s.as_bytes();let mut out=Vec::new();let mut i=0;while i<b.len(){if b[i]==b'\\'{if i+3>=b.len()||!b[i+1..i+4].iter().all(|c|matches!(*c,b'0'..=b'7')){return Err(bad())}out.push((b[i+1]-b'0')*64+(b[i+2]-b'0')*8+b[i+3]-b'0');i+=4;}else{out.push(b[i]);i+=1;}}use std::os::unix::ffi::OsStringExt;Ok(PathBuf::from(OsString::from_vec(out)))}
pub struct Context{scope_identities:BTreeMap<PathBuf,(u64,u64)>,binary:PathBuf,binary_hash:String,_binary:File,_parent:crate::DirectoryBinding,root:crate::DirectoryBinding,writable:Vec<crate::DirectoryBinding>,program:PathBuf,program_identity:(u64,u64),_program:File,namespaces:[PathBuf;3]}
impl Context{
 pub fn new(binary:&Path,expected:&str,root:&Path,writable:&[PathBuf],program:&Path)->io::Result<Self>{
  if expected.len()!=64||!expected.bytes().all(|c|c.is_ascii_hexdigit())||!binary.is_absolute()||!program.is_absolute(){return Err(bad())}
  let parent=crate::DirectoryBinding::open(binary.parent().ok_or_else(bad)?)?;
  let mut file=parent.open_source_file(binary.file_name().and_then(|n|n.to_str()).ok_or_else(bad)?)?;
  if hash(&mut file)?!=expected{return Err(bad())}
  let root=crate::DirectoryBinding::open(root)?;let mut roots=Vec::new();
  for p in writable{let dir=crate::DirectoryBinding::open(p)?;if !crate::path_within(dir.path(),root.path())?{return Err(bad())}roots.push(dir);}
  let scope_identities=std::iter::once(root.path()).chain(roots.iter().map(|p|p.path())).map(|p|identity(p).map(|id|(p.to_owned(),id))).collect::<io::Result<BTreeMap<_,_>>>()?;
  let program=program.canonicalize()?;let program_identity=identity(&program)?;let program_file=File::open(&program)?;
  let namespaces=[fs::read_link("/proc/self/ns/mnt")?,fs::read_link("/proc/self/ns/net")?,fs::read_link("/proc/self/ns/user")?];
  Ok(Self{scope_identities,binary:binary.canonicalize()?,binary_hash:expected.into(),_binary:file,_parent:parent,root,writable:roots,program,program_identity,_program:program_file,namespaces})
 }
 pub(crate) fn command(&self,args:&[OsString],cwd:&Path)->io::Result<(PathBuf,Vec<OsString>)>{
  if !crate::path_within(cwd,self.root.path())?||hash(&mut File::open(&self.binary)?)?!=self.binary_hash||identity(&self.program)?!=self.program_identity{return Err(bad())}
  let mut out=vec!["--unshare-all".into(),"--disable-userns".into(),"--die-with-parent".into(),"--new-session".into(),"--cap-drop".into(),"ALL".into()];
  for p in ["/usr","/bin","/sbin","/lib","/lib64"]{if Path::new(p).exists(){out.extend(["--ro-bind".into(),p.into(),p.into()]);}}
  out.extend(["--ro-bind".into(),self.root.path().as_os_str().into(),self.root.path().as_os_str().into()]);
  for p in &self.writable{out.extend(["--bind".into(),p.path().as_os_str().into(),p.path().as_os_str().into()]);}
  if !["/usr","/bin","/sbin","/lib","/lib64"].iter().any(|p|self.program.starts_with(p))&&!self.program.starts_with(self.root.path()){out.extend(["--ro-bind".into(),self.program.as_os_str().into(),self.program.as_os_str().into()]);}
  out.extend(["--proc".into(),"/proc".into(),"--dev".into(),"/dev".into(),"--chdir".into(),cwd.as_os_str().into(),"--remount-ro".into(),"/".into(),"--".into(),self.program.as_os_str().into()]);out.extend_from_slice(args);Ok((self.binary.clone(),out))
 }
 fn payload(&self,pid:u32)->io::Result<crate::process_identity::Identity>{
  let before=crate::process_identity::capture(pid)?.ok_or_else(bad)?;let proc=PathBuf::from(format!("/proc/{pid}"));
  if identity(&proc.join("exe"))?!=self.program_identity{return Err(bad())}
  for (i,name) in ["mnt","net","user"].iter().enumerate(){if fs::read_link(proc.join(format!("ns/{name}")))?==self.namespaces[i]{return Err(bad())}}
  let status=bounded(&proc.join("status"),65536)?;
  for name in ["CapEff:","CapPrm:","CapAmb:"]{let v=status.lines().find_map(|l|l.strip_prefix(name)).ok_or_else(bad)?.trim();if u64::from_str_radix(v,16).map_err(|_|bad())?!=0{return Err(bad())}}
  if status.lines().find_map(|l|l.strip_prefix("NoNewPrivs:")).map(str::trim)!=Some("1"){return Err(bad())}
  let mounts=bounded(&proc.join("mountinfo"),1024*1024)?;let mut found=BTreeSet::new();let mut root_readonly=false;
  for line in mounts.lines(){let f=line.split_whitespace().collect::<Vec<_>>();if f.len()<10{return Err(bad())}let mount=decode(f[4])?;let rw=f[5].split(',').any(|s|s=="rw");
   if mount==Path::new("/"){root_readonly=!rw;}
   let permitted=mount==Path::new("/")||mount.starts_with(self.root.path())||mount==self.program||["/usr","/bin","/sbin","/lib","/lib64","/proc","/dev"].iter().any(|p|mount.starts_with(p));
   if !permitted{return Err(bad())}
   if rw && !self.writable.iter().any(|p|mount.starts_with(p.path())) && !mount.starts_with("/proc") && !mount.starts_with("/dev"){return Err(bad())}
   if mount==self.root.path(){if rw&&!self.writable.iter().any(|p|p.path()==mount){return Err(bad())}found.insert(mount.clone());}
   for writable in &self.writable{if mount==writable.path(){if !rw{return Err(bad())}found.insert(mount.clone());}}
  }
  if !root_readonly||!found.contains(self.root.path())||self.writable.iter().any(|p|!found.contains(p.path())){return Err(bad())}
  for path in std::iter::once(self.root.path()).chain(self.writable.iter().map(|p|p.path())){let rel=path.strip_prefix("/").map_err(|_|bad())?;let expected=self.scope_identities.get(path).ok_or_else(bad)?;if identity(path)?!=*expected||identity(&proc.join("root").join(rel))?!=*expected{return Err(bad())}}
  let network=bounded(&proc.join("net/dev"),65536)?;if network.lines().skip(2).filter_map(|line|line.split_once(':').map(|(name,_)|name.trim())).any(|name|name!="lo"){return Err(bad())}
  if crate::process_identity::capture(pid)?.as_ref()!=Some(&before){return Err(bad())}Ok(before)
 }
 pub(crate) fn observe(&self,owner:u32)->io::Result<Option<(PathBuf,Vec<PathBuf>,crate::process_identity::Identity)>>{
  let owner_before=crate::process_identity::capture(owner)?.ok_or_else(bad)?;
  let mut pending=vec![owner];let mut seen=BTreeSet::new();let mut observed=None;
  while let Some(pid)=pending.pop(){if !seen.insert(pid){continue}if seen.len()>256{return Err(bad())}
   if let Ok(proof)=self.payload(pid){if observed.is_some(){return Err(bad())}observed=Some(proof);}
   let children=match bounded(&PathBuf::from(format!("/proc/{pid}/task/{pid}/children")),65536){Ok(v)=>v,Err(e) if e.kind()==io::ErrorKind::NotFound=>continue,Err(e)=>return Err(e)};
   for child in children.split_whitespace(){pending.push(child.parse().map_err(|_|bad())?);}
  }
  if crate::process_identity::capture(owner)?.as_ref()!=Some(&owner_before){return Err(bad())}
  Ok(observed.map(|identity|(self.root.path().to_owned(),self.writable.iter().map(|p|p.path().to_owned()).collect(),identity)))
 }
}
