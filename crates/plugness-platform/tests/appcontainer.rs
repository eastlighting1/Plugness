#![cfg(all(windows,feature="test-fixtures"))]
//! Native execution checks for actual kernel isolation and ACL recovery effects.
use std::{path::PathBuf,fs,time::{Duration,Instant},ffi::OsString};
fn shell()->PathBuf{PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/WindowsPowerShell/v1.0/powershell.exe")}
fn quote(p:&std::path::Path)->String{p.to_str().unwrap().replace('\'',"''")}
fn wait(child:&mut plugness_platform::ContainedChild){let until=Instant::now()+Duration::from_secs(10);loop{if child.try_wait().unwrap().is_some(){break}assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(10));}}
#[test]
fn kernel_denies_outside_write_and_loopback_restores_original_acls(){
    let root=std::env::temp_dir().join(format!("plugness-appcontainer-test-{}",std::process::id()));let owner=plugness_platform::PrivateDirectory::create(&root).unwrap();
    let cell=root.join("cell");fs::create_dir(&cell).unwrap();let allowed=cell.join("allowed");fs::create_dir(&allowed).unwrap();let input=cell.join("input.txt");fs::write(&input,b"readonly").unwrap();
    let listener=std::net::TcpListener::bind("127.0.0.1:0").unwrap();listener.set_nonblocking(true).unwrap();
    let original=plugness_platform::app_container::acl_snapshot(&input).unwrap();let original_root=plugness_platform::app_container::acl_snapshot(&cell).unwrap();
    let script=format!("$ErrorActionPreference='Stop';[IO.File]::WriteAllText('{}','allowed');try{{[IO.File]::WriteAllText('{}','forbidden')}}catch{{}};try{{[IO.File]::WriteAllText('{}','changed')}}catch{{}};$c=New-Object Net.Sockets.TcpClient;try{{$t=$c.ConnectAsync('127.0.0.1',{});$t.Wait(500)}}catch{{}};$c.Dispose()",quote(&allowed.join("output.txt")),quote(&root.join("outside.txt")),quote(&input),listener.local_addr().unwrap().port());
    let env=vec![(OsString::from("SystemRoot"),std::env::var_os("SystemRoot").unwrap())];let args=vec!["-NoProfile".into(),"-NonInteractive".into(),"-Command".into(),script.into()];
    let context=plugness_platform::app_container::Context::new(&root.join("journals"),&cell,&[allowed.clone()],&shell()).unwrap();
    let mut child=plugness_platform::ContainedChild::spawn_appcontainer(&shell(),&args,&cell,&env,context).unwrap();child.stdin.take();wait(&mut child);drop(child);
    assert_eq!(fs::read(allowed.join("output.txt")).unwrap(),b"allowed");assert!(!root.join("outside.txt").exists());assert_eq!(fs::read(&input).unwrap(),b"readonly");assert!(matches!(listener.accept(),Err(e)if e.kind()==std::io::ErrorKind::WouldBlock));
    assert_eq!(plugness_platform::app_container::acl_snapshot(&input).unwrap(),original);assert_eq!(plugness_platform::app_container::acl_snapshot(&cell).unwrap(),original_root);assert_eq!(fs::read_dir(root.join("journals")).unwrap().count(),0);
    drop(owner);fs::remove_dir_all(root).unwrap();
}
#[test]
#[ignore="subprocess crash fixture"]
fn appcontainer_crash_worker(){
    let root=PathBuf::from(std::env::var_os("APP_CONTAINER_FIXTURE_ROOT").unwrap());let cell=root.join("cell");
    let context=plugness_platform::app_container::Context::new(&root.join("journals"),&cell,&[cell.clone()],&shell()).unwrap();
    let child=plugness_platform::ContainedChild::spawn_appcontainer(&shell(),&["-NoProfile".into(),"-Command".into(),"Start-Sleep -Seconds 60".into()],&cell,&[("SystemRoot".into(),std::env::var_os("SystemRoot").unwrap())],context).unwrap();
    fs::write(root.join("child-pid"),child.id().to_string()).unwrap();std::process::exit(19);
}
#[test]
fn crashed_owner_recovers_acl_journal_after_kernel_job_cleanup(){
    let root=std::env::temp_dir().join(format!("plugness-appcontainer-crash-{}",std::process::id()));let owner=plugness_platform::PrivateDirectory::create(&root).unwrap();let cell=root.join("cell");fs::create_dir(&cell).unwrap();let original=plugness_platform::app_container::acl_snapshot(&cell).unwrap();
    let child=std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact","appcontainer_crash_worker","--ignored"]).env("APP_CONTAINER_FIXTURE_ROOT",&root).output().unwrap();assert_eq!(child.status.code(),Some(19));
    let pid=fs::read_to_string(root.join("child-pid")).unwrap().parse().unwrap();let until=Instant::now()+Duration::from_secs(5);while plugness_platform::process_identity::capture(pid).unwrap().is_some(){assert!(Instant::now()<until);std::thread::sleep(Duration::from_millis(10));}
    plugness_platform::app_container::recover(&root.join("journals")).unwrap();assert_eq!(plugness_platform::app_container::acl_snapshot(&cell).unwrap(),original);assert_eq!(fs::read_dir(root.join("journals")).unwrap().count(),0);drop(owner);fs::remove_dir_all(root).unwrap();
}

#[test]
fn caller_ownership_token_survives_lowbox_launch_and_invalid_token_is_rejected(){
    let root=std::env::temp_dir().join(format!("plugness-appcontainer-token-{}",std::process::id()));
    let owner=plugness_platform::PrivateDirectory::create(&root).unwrap();
    let cell=root.join("cell");fs::create_dir(&cell).unwrap();
    let original=plugness_platform::app_container::acl_snapshot(&cell).unwrap();
    let token="a".repeat(64);
    // LOCALAPPDATA is deliberately absent: the launcher must resolve the OS
    // known folder without inheriting the rest of the parent's environment.
    let env=vec![("SystemRoot".into(),std::env::var_os("SystemRoot").unwrap()),("PLUGNESS_PROCESS_GROUP_TOKEN".into(),token.clone().into())];
    let context=plugness_platform::app_container::Context::new(&root.join("journals"),&cell,&[],&shell()).unwrap();
    let mut child=plugness_platform::ContainedChild::spawn_appcontainer(&shell(),&["-NoProfile".into(),"-Command".into(),"Start-Sleep -Seconds 30".into()],&cell,&env,context).unwrap();
    assert_eq!(child.recovery_identity().unwrap().unwrap().group_token,Some(token));
    let observed=child.live_containment().unwrap().unwrap();assert!(observed.network_denied());
    child.kill().unwrap();wait(&mut child);drop(child);
    let context=plugness_platform::app_container::Context::new(&root.join("journals"),&cell,&[],&shell()).unwrap();
    let result=plugness_platform::ContainedChild::spawn_appcontainer(&shell(),&[],&cell,&[("PLUGNESS_PROCESS_GROUP_TOKEN".into(),"invalid".into())],context);
    assert!(matches!(result,Err(error) if error.kind()==std::io::ErrorKind::InvalidInput));
    assert_eq!(plugness_platform::app_container::acl_snapshot(&cell).unwrap(),original);
    assert_eq!(fs::read_dir(root.join("journals")).unwrap().count(),0);
    drop(owner);fs::remove_dir_all(root).unwrap();
}
