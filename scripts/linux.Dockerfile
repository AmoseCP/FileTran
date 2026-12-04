# Debian 11 supplies the glibc 2.31 compatibility baseline for the portable builds.
FROM rust:1-bullseye AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
COPY web/ web/
COPY assets/ assets/
COPY scripts/ scripts/
COPY README.md ./
RUN cargo test --locked --release && scripts/package-linux.sh

FROM scratch
COPY --from=build /src/dist/ /
