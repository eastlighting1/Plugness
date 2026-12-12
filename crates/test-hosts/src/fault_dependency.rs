//! Native adversarial dependency for FEP/extension fault campaigns only.
use serde_json::{Value,json};
use std::{fs,io::{self,BufRead,Write},path::PathBuf,time::Duration};
fn main(){
    let root=std::env::var_os("PLUGNESS_ROOT").map(PathBuf::from).unwrap_or_else(||std::env::current_dir().unwrap());
    let script:Value=serde_json::from_slice(&fs::read(root.join("fault-native.json")).expect("fault script")).unwrap();
    fs::write(root.join("fault-native.pid"),std::process::id().to_string()).unwrap();
    let mode=script["mode"].as_str().unwrap();
    for line in io::stdin().lock().lines(){let request:Value=serde_json::from_str(&line.unwrap()).unwrap();
        if request["method"]=="handshake" {println!("{}",json!({"jsonrpc":"2.0","id":request["id"],"result":{"name":"fault","version":"0.1.0","protocol":1,"irVersion":"plugness.dev/ir/v1alpha1","irVersions":["plugness.dev/ir/v1alpha1"],"capabilities":[]}}));io::stdout().flush().unwrap();continue}
        let config:Value=serde_json::from_slice(&fs::read(root.join("home/failpoints.json")).unwrap()).unwrap();
        let point=script["point"].as_str().unwrap();let action=config[point]["action"].as_str().unwrap();assert_eq!(config[point]["nth"],1);
        eprintln!("PLUGNESS_FAILPOINT_FIRED {point} {action}");io::stderr().flush().unwrap();fs::write(root.join("fault-native.witness"),format!("{point} {action}")).unwrap();
        match mode {"crash"=>std::process::exit(23),"invalid_json"=>{println!("{{invalid json");io::stdout().flush().unwrap();},"delay"=>std::thread::sleep(Duration::from_secs(5)),"oversize"=>{let bytes=vec![b'x';2*1024*1024];io::stdout().write_all(&bytes).unwrap();io::stdout().flush().unwrap();},_=>panic!("unknown fault mode")}
        // Keep the dependency alive after malformed output: the core must kill it.
        loop{std::thread::sleep(Duration::from_secs(1));}
    }
}
