# Document-Processing-System

> **DocuStream** - End-to-end intelligent document processing pipeline (Go Orchestrator + Rust Workers).

---

**DocuStream** is a distributed document processing system featuring a Go orchestration layer and a Rust worker for heavy PDF/DOCX processing with layout analysis.

## 🛠️ Architecture

```
┌─────────────────┐     ┌─────────────────┐
│ Go Orchestrator │────>│   Rust Worker   │
│                 │     │                 │
│  • Job Queue    │     │  • PDF Parsing  │
│  • API Gateway  │     │  • Layout       │
│  • Result Cache │     │    Analysis     │
└─────────────────┘     └─────────────────┘
```

### Components
| Service            | Language | Purpose              |
|--------------------|----------|----------------------|
| `go-orchestrator/` | Go       | Job management & API |
| `rust-worker/`     | Rust     | Document processing  |

## 📁 Project Structure

```
Document-Processing-System/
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

## 📄 License
MIT
