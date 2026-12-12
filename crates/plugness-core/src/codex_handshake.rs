//! Initialize one supervised connection under a single monotonic deadline.
use crate::codex_process::{self, Process};
use plugness_ir::{
    codex_connection::{Connection, Event},
    codex_wire::{Message, RpcError},
};
use serde_json::{Map, Value};
use std::time::{Duration, Instant};

pub struct Initialized {
    pub server: Value,
    pub notifications: Vec<Message>,
}
#[derive(Debug)]
pub struct Error {
    pub cause: &'static str,
    pub transport: Option<Box<codex_process::Error>>,
    pub protocol: Option<Box<plugness_ir::codex_connection::Error>>,
    pub cleanup: Option<Box<codex_process::Error>>,
}
fn failure(cause: &'static str) -> Error {
    Error {
        cause,
        transport: None,
        protocol: None,
        cleanup: None,
    }
}
fn transport(error: codex_process::Error) -> Error {
    Error {
        transport: Some(Box::new(error)),
        ..failure("transport")
    }
}
fn protocol(error: plugness_ir::codex_connection::Error) -> Error {
    Error {
        protocol: Some(Box::new(error)),
        ..failure("protocol")
    }
}
pub fn initialize(
    process: &mut Process,
    connection: &mut Connection,
    name: &str,
    version: &str,
    timeout: Duration,
) -> Result<Initialized, Error> {
    initialize_with_experimental(process, connection, name, version, timeout, false)
}
pub fn initialize_with_experimental(
    process: &mut Process, connection: &mut Connection, name: &str, version: &str,
    timeout: Duration, experimental: bool,
) -> Result<Initialized, Error> {
    let result = run(process, connection, name, version, timeout, experimental);
    match result {
        Ok(initialized) => Ok(initialized),
        Err(mut error) => {
            connection.close();
            error.cleanup = process.close().err().map(Box::new);
            Err(error)
        }
    }
}
fn run(
    process: &mut Process,
    connection: &mut Connection,
    name: &str,
    version: &str,
    timeout: Duration,
    experimental: bool,
) -> Result<Initialized, Error> {
    let start = Instant::now();
    let remaining = || {
        timeout
            .checked_sub(start.elapsed())
            .filter(|duration| !duration.is_zero())
            .ok_or_else(|| failure("handshake_timeout"))
    };
    let message = connection
        .begin_initialize_with_experimental(name, version, experimental)
        .map_err(protocol)?;
    process
        .send_timeout(&message, remaining()?)
        .map_err(transport)?;
    let mut notifications = Vec::new();
    loop {
        let message = process
            .receive(remaining()?)
            .map_err(transport)?
            .ok_or_else(|| failure("handshake_eof"))?;
        match connection.receive(message).map_err(protocol)? {
            Event::SendInitialized {
                message, result, ..
            } => {
                process
                    .send_timeout(&message, remaining()?)
                    .map_err(transport)?;
                connection.mark_initialized_sent().map_err(protocol)?;
                return Ok(Initialized {
                    server: result,
                    notifications,
                });
            }
            Event::Notification {
                method,
                params,
                extra,
            } => {
                if notifications.len() >= 32 {
                    return Err(failure("handshake_events_limit"));
                }
                notifications.push(Message::Notification {
                    method,
                    params,
                    extra,
                });
            }
            Event::ServerRequest { id, .. } => {
                // A pre-initialization request cannot gain permission to act.
                let refusal = Message::Response {
                    id,
                    result: Err(RpcError {
                        code: -32002,
                        message: "Client is not initialized".into(),
                        data: None,
                        extra: Map::new(),
                    }),
                    extra: Map::new(),
                };
                process
                    .send_timeout(&refusal, remaining()?)
                    .map_err(transport)?;
                return Err(failure("request_before_initialized"));
            }
            Event::Response { .. } => return Err(failure("unexpected_handshake_response")),
        }
    }
}
