//! `emu-harness`: the harness from the command line. From 2.0's `main.rs`.

#[cfg(unix)]
mod cli;

fn main() -> std::process::ExitCode {
    #[cfg(unix)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        match cli::run(&args) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e:#}");
                std::process::ExitCode::FAILURE
            }
        }
    }
    #[cfg(not(unix))]
    {
        eprintln!("the emulator harness is Unix only");
        std::process::ExitCode::FAILURE
    }
}
