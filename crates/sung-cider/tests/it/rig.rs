//! The stand-in and a way to look into it.

use std::io::{BufRead as _, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde_json::Value;
use sung_cider::{Account, Connection};
use sung_model::{Link, Secret};
use sung_net::{Cancel, Client, Limits, Method, Question};

pub(crate) const TOKEN: &str = "a-token";

pub(crate) struct Cider {
    program: Child,
    pub(crate) address: Arc<str>,
    client: Client,
}

impl Cider {
    pub(crate) fn start() -> Self {
        let mut program = Command::new("python3")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/cider.py"))
            .arg(TOKEN)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut port = String::new();
        let mut output = BufReader::new(program.stdout.take().unwrap());
        output.read_line(&mut port).unwrap();
        Self {
            program,
            address: format!("http://127.0.0.1:{}", port.trim()).into(),
            client: Client::new("test"),
        }
    }

    pub(crate) fn ask(&self, path: &str, body: Option<&Value>) -> Value {
        let body = body.map(Value::to_string);
        let question = Question {
            url: &format!("{}/fixture/{path}", self.address),
            headers: &[],
            method: body
                .as_deref()
                .map_or(Method::Get, |body| Method::Post(body.as_bytes())),
        };
        let limits = Limits {
            bytes: 1 << 24,
            time: Duration::from_secs(5),
        };
        let answer = self.client.ask(&question, limits, &Cancel::new());
        serde_json::from_slice(&answer.unwrap()).unwrap()
    }

    /// What happens at Cider's own window.
    pub(crate) fn set(&self, change: &Value) {
        self.ask("set", Some(change));
    }

    pub(crate) fn state(&self) -> Value {
        self.ask("state", None)
    }

    /// The requests to paths that end like this.
    pub(crate) fn asked(&self, end: &str) -> Vec<Value> {
        let log = self.ask("log", None);
        let log = log.as_array().unwrap().iter();
        log.filter(|one| one[1].as_str().unwrap().ends_with(end))
            .cloned()
            .collect()
    }

    pub(crate) fn account(&self, token: &str) -> Account {
        Account {
            address: Arc::clone(&self.address),
            token: (!token.is_empty()).then(|| Secret::new(token)),
        }
    }

    /// A connection to it, and what it says about itself.
    pub(crate) fn connection(&self, token: &str) -> (Connection, Arc<Mutex<Vec<Link>>>) {
        let links = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&links);
        let connection = Connection::new(Client::new("test"), move |link| told.lock().push(link));
        connection.set(Some(self.account(token)));
        (connection, links)
    }

    /// Closes it, as when somebody quits Cider.
    pub(crate) fn close(&mut self) {
        self.program.kill().ok();
        self.program.wait().ok();
    }
}

impl Drop for Cider {
    fn drop(&mut self) {
        self.close();
    }
}
