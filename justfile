default:
    just --list

build:
    cargo build --release

install:
    cargo install --path .
