FROM rust:1-slim AS web
RUN rustup target add wasm32-unknown-unknown && cargo install wasm-bindgen-cli --version 0.2.130 --locked
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target bash web/build.sh && gzip -9k dist/tenths_bg.wasm dist/tenths.js

FROM nginx:alpine
COPY web/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=web /src/dist /usr/share/nginx/html
EXPOSE 80
