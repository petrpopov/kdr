# Образ сборщика KDR на сервере CI (main): Linux x86_64 и Windows x86_64 (mingw-w64).
# Собирается на сервере: docker build -t kdr-ci-linux:1 -f ci/linux.Dockerfile ci
# Версию Rust поднимать вместе с локальным тулчейном и тегом образа в .woodpecker/*.yaml.
FROM rust:1.97.1-bookworm
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      pkg-config libasound2-dev python3 zip \
      gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 \
 && curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg -o /usr/share/keyrings/githubcli.gpg \
 && echo "deb [signed-by=/usr/share/keyrings/githubcli.gpg] https://cli.github.com/packages stable main" > /etc/apt/sources.list.d/github-cli.list \
 && apt-get update && apt-get install -y --no-install-recommends gh \
 && rm -rf /var/lib/apt/lists/* \
 && rustup component add clippy rustfmt \
 && rustup target add x86_64-pc-windows-gnu
ENV CARGO_TERM_COLOR=always CARGO_INCREMENTAL=0
