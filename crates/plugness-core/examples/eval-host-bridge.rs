//! JSON-only compiled native evaluation entry point. No model is started when
//! a qualified compiled adapter is absent; no synthetic success export exists.
use std::io::{Read,Write};
fn main(){
    if plugness_core::eval_native::install().is_err(){std::process::exit(4);}
    let result=(||{let mut bytes=Vec::new();std::io::stdin().take(2*1024*1024+1).read_to_end(&mut bytes).map_err(|_|plugness_core::eval_runtime::Error::invalid("eval_stdin"))?;
        if bytes.len()>2*1024*1024{return Err(plugness_core::eval_runtime::Error::invalid("eval_request_limit"))}
        let value=plugness_ir::document::parse_unique_json(&bytes).map_err(|_|plugness_core::eval_runtime::Error::invalid("eval_request_json"))?;
        let request=plugness_core::eval_runtime::Request::parse(value)?;plugness_core::eval_runtime::run(&request)
    })();
    let (value,exit)=match result{Ok(v)=>(v,0),Err(e)=>(e.value(),4)};
    let mut output=std::io::stdout().lock();let _=serde_json::to_writer(&mut output,&value);let _=output.write_all(b"\n");drop(output);std::process::exit(exit);
}
