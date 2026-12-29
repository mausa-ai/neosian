//! JSON-RPC with a program that neosian started beside a terminal. Every answer
//! comes back with what was wanted of it, so one loop can hold many sessions.

use std::collections::HashMap;
use std::io;
use std::time::Duration;

use serde_json::{Value, json};

/// A way to the program, one message at a time.
pub trait Wire {
    fn send(&mut self, message: &str) -> io::Result<()>;
    /// The next message, or nothing after `longest`. An error is the end.
    fn next(&mut self, longest: Duration) -> io::Result<Option<String>>;
}

/// What came: an answer to `Wanted`, or something the program says or asks.
#[derive(Debug)]
pub enum Message<Wanted> {
    Answer(Wanted, Result<Value, String>),
    /// With an ID it waits for a reply.
    Said(Option<Value>, String, Value),
}

pub struct Rpc<Line, Wanted> {
    line: Line,
    count: u64,
    waits: HashMap<u64, Wanted>,
}

impl<Line: Wire, Wanted> Rpc<Line, Wanted> {
    pub fn new(line: Line) -> Self {
        Self {
            line,
            count: 0,
            waits: HashMap::new(),
        }
    }

    fn write(&mut self, mut message: Value) -> io::Result<()> {
        message["jsonrpc"] = json!("2.0");
        self.line.send(&message.to_string())
    }

    pub fn call(&mut self, method: &str, params: &Value, wanted: Wanted) -> io::Result<()> {
        self.count += 1;
        self.waits.insert(self.count, wanted);
        self.write(json!({"id": self.count, "method": method, "params": params}))
    }

    pub fn tell(&mut self, method: &str) -> io::Result<()> {
        self.write(json!({"method": method}))
    }

    pub fn reply(&mut self, id: &Value, result: &Value) -> io::Result<()> {
        self.write(json!({"id": id, "result": result}))
    }

    pub fn next(&mut self, longest: Duration) -> io::Result<Option<Message<Wanted>>> {
        let Some(text) = self.line.next(longest)? else {
            return Ok(None);
        };
        let Ok(mut message) = serde_json::from_str::<Value>(&text) else {
            return Ok(None);
        };
        let id = message.get("id").filter(|id| !id.is_null()).cloned();
        if let Some(method) = message["method"].as_str().map(str::to_owned) {
            let params = message["params"].take();
            return Ok(Some(Message::Said(id, method, params)));
        }
        let wanted = id
            .and_then(|id| id.as_u64())
            .and_then(|id| self.waits.remove(&id));
        Ok(wanted.map(|wanted| {
            let result = match message.get("error").filter(|error| !error.is_null()) {
                Some(error) => Err(error["message"].as_str().unwrap_or("error").to_owned()),
                None => Ok(message["result"].take()),
            };
            Message::Answer(wanted, result)
        }))
    }
}
