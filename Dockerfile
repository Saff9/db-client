# QueryForge - self-hosted web build (serves UI + API on one port)
# Build: docker build -t queryforge .
# Run:   docker run --rm -p 8787:8787 -v queryforge-data:/root/.local/share/queryforge queryforge
# Open:  http://localhost:8787

FROM node:20-bookworm-slim AS frontend
WORKDIR /app/frontend
COPY frontend/package*.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1.82-bookworm AS backend
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/server ./apps/server
# Copy frontend dist for static serving path resolution at runtime
RUN mkdir -p frontend/dist
COPY --from=frontend /app/frontend/dist ./frontend/dist
RUN cargo build --release -p qf-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=backend /app/target/release/qf-server /usr/local/bin/qf-server
COPY --from=frontend /app/frontend/dist /app/frontend/dist
ENV HOST=0.0.0.0
ENV PORT=8787
ENV QF_STATIC_DIR=/app/frontend/dist
EXPOSE 8787
CMD ["qf-server"]
