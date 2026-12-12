use plugness_platform::{ContainedChild,process_identity};
use std::{fs,path::PathBuf,process::Command,time::{Duration,Instant}};
#[test]
fn native_owned_worker(){
    let Some(root)=std::env::var_os("PLUGNESS_RECOVERY_FIXTURE")else{return};let root=PathBuf::from(root);
    if std::env::var("PLUGNESS_RECOVERY_ROLE").unwrap()=="parent" {
        let mut child=Command::new(std::env::current_exe().unwrap()).args(["--exact","native_owned_worker","--nocapture"]).env("PLUGNESS_RECOVERY_ROLE","leaf").spawn().unwrap();
        fs::write(root.join("grandchild.pid"),child.id().to_string()).unwrap();
        if std::env::var("PLUGNESS_RECOVERY_PARENT_EXIT").as_deref()==Ok("1"){std::process::exit(0)}
        let _=child.wait();
    }else{loop{std::thread::sleep(Duration::from_millis(100));}}
}
fn campaign(parent_exits:bool,planned:bool){
    let manifest=PathBuf::from(env!("CARGO_MANIFEST_DIR"));let mut nonce=[0u8;8];getrandom::fill(&mut nonce).unwrap();let nonce=u64::from_le_bytes(nonce);let root=manifest.ancestors().nth(2).unwrap().join(format!(".process-recovery-{}-{parent_exits}-{planned}-{nonce}",std::process::id()));fs::create_dir(&root).unwrap();
    let exe=std::env::current_exe().unwrap();let mut environment=vec![("PLUGNESS_RECOVERY_FIXTURE".into(),root.as_os_str().to_owned()),("PLUGNESS_RECOVERY_ROLE".into(),"parent".into()),("PLUGNESS_RECOVERY_PARENT_EXIT".into(),if parent_exits{"1"}else{"0"}.into())];
    for key in ["SystemRoot","PATH","TMP","TEMP"]{if let Some(v)=std::env::var_os(key){environment.push((key.into(),v));}}
    let mut owned=ContainedChild::spawn_with_args(&exe,&["--exact".into(),"native_owned_worker".into(),"--nocapture".into()],&root,&environment).unwrap();let mut identity=owned.recovery_identity().unwrap().unwrap();if planned{identity.pid=0;identity.birth="pending".into();}
    let deadline=Instant::now()+Duration::from_secs(10);while !root.join("grandchild.pid").exists(){assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));}
    let pid=fs::read_to_string(root.join("grandchild.pid")).unwrap().parse::<u32>().unwrap();
    if parent_exits {
        loop {
            #[cfg(windows)] let alive=ContainedChild::observe_pid_running(identity.pid).unwrap();
            #[cfg(target_os="linux")] let alive=fs::read_to_string(format!("/proc/{}/stat",identity.pid)).is_ok_and(|v|!v.rsplit_once(") ").unwrap().1.starts_with('Z'));
            if !alive {break}assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));
        }
    }
    process_identity::terminate(&identity,Duration::from_secs(5)).unwrap();
    while owned.try_wait().unwrap().is_none(){assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(2));}
    #[cfg(windows)] assert!(!ContainedChild::observe_pid_running(pid).unwrap());
    #[cfg(target_os="linux")] {let stat=fs::read_to_string(format!("/proc/{pid}/stat"));assert!(stat.is_err()||stat.unwrap().rsplit_once(") ").unwrap().1.starts_with('Z'));}
    // Replay never targets an unrelated process even after native owner teardown.
    process_identity::terminate(&identity,Duration::from_secs(5)).unwrap();drop(owned);fs::remove_dir_all(root).unwrap();
}
#[test]fn native_owner_recovery_terminates_descendants(){campaign(false,false)}
#[test]fn native_owner_recovery_survives_leader_exit(){campaign(true,false)}

#[test]fn durable_spawn_intent_recovers_before_pid_publication(){campaign(false,true)}
