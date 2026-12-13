//! The `bms mcp` command: this program as an assistant's tool server.
//!
//! The Model Context Protocol is JSON-RPC 2.0, one message per line over
//! standard input and output, and nothing else — which is why nothing in this
//! command may print: [`protocol`] owns the output stream, and every
//! complaint goes to the log on standard error, where a client can ignore it.
//! The session is a reference desk, not a front door: it answers from
//! compiled-in knowledge and checks files with the importer's own parser, and
//! never opens the database.

mod protocol;
mod tools;

use std::io::{self, BufRead, Write};

use anyhow::{Context, Result};

/// Serve one session, until standard input closes.
pub(crate) fn serve() -> Result<bool> {
    let tools = tools::Tools::new();
    let stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    for line in stdin.lines() {
        let line = line.context("reading the session")?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = protocol::answer(&line, &tools) {
            writeln!(stdout, "{answer}").context("answering the session")?;
            stdout.flush().context("answering the session")?;
        }
    }
    Ok(true)
}
