#![windows_subsystem = "windows"]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    git_client_lite::app::run(git_client_lite::startup::folder_argument(&args));
}
