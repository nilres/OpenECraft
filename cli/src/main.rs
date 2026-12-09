//! OpenECraft command line – edits projects and maintains the parts server without a
//! window, and offers the same tools to AI agents as a Model Context Protocol server
//! (`openecraft-cli mcp`).
//!
//! Every command is a tool of [`tools`]; the command line ([`command_line`]) and the
//! MCP server only differ in how they pass the parameters and print the result.

mod args;
mod command_line;
mod mcp;
mod parts_server;
mod session;
#[cfg(test)]
mod testing;
mod tools;
mod vault;

use openecraft_i18n::tr_fmt;
use std::process::ExitCode;

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    install_computer();
    for note in openecraft_client::places::install_settings() {
        eprintln!("{note}");
    }
    match command_line::run(&argv) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", tr_fmt!("Error: {}", e));
            ExitCode::FAILURE
        }
    }
}

/// Puts the record of this computer's working copies in place, the file the editor
/// shares ([`openecraft_core::working_copy`]); without one that can be written, a record
/// of this run alone.
fn install_computer() {
    use openecraft_core::working_copy::{self, FILE};
    if let Err(e) = working_copy::install_file(openecraft_client::places::machine_data_dir("OpenECraft").map(|d| d.join(FILE))) {
        eprintln!("{e}");
    }
}
