//! Keeps a Mac with Apple silicon awake until the work is done.

fn main() {
    env_logger::init();
    yoake::run();
}
