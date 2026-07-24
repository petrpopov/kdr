//! KDR — final linked game binary. The executable stays thin; `kdgame` owns boot/menu logic.

fn main() {
    std::process::exit(kdgame::run());
}
