# Ecliptic Event - Document Processing System

> 📄 **Go Orchestrator + Rust Worker** - A distributed document processing system with semantic layout analysis and structured extraction.

## 📋 Overview

Ecliptic Event is a multi-service document processing system featuring a Go orchestration layer and a Rust worker for heavy PDF/DOCX processing with layout analysis.

---

## 🛠️ Architecture

```
┌─────────────────┐     ┌─────────────────┐
│  Go Orchestrator│────▶│   Rust Worker   │
│                 │     │                 │
│  • Job Queue    │     │  • PDF Parsing  │
│  • API Gateway  │     │  • Layout       │
│  • Result Cache │     │    Analysis     │
└─────────────────┘     └─────────────────┘
```

### Components
| Service | Language | Purpose |
|---------|----------|---------|
| `go-orchestrator/` | Go | Job management & API |
| `rust-worker/` | Rust | Document processing |

---

## 📁 Project Structure

```
ecliptic-event/
├── go-orchestrator/    # Go API & job manager
│   ├── main.go
│   └── handlers/
├── rust-worker/        # Rust processing engine
│   └── src/
│       ├── main.rs
│       └── extraction/
│           └── layout.rs   # Layout analysis
└── docker-compose.yml
```

---

## 🚀 Getting Started

```bash
# Start all services
docker-compose up -d

# Or run individually:
# Go Orchestrator
cd go-orchestrator && go run .

# Rust Worker
cd rust-worker && cargo run --release
```

---

## 📄 License
MIT
