# Dev commands for Explorator
set dotenv-load := true

# Run the Rust backend
backend:
    cd backend && cargo run

# Run the SvelteKit frontend
frontend:
    cd frontend && npm run dev

# Run both backend and frontend
dev:
    just backend & just frontend

# Check Rust compiles
check:
    cd backend && cargo check

# Build frontend for production
build-frontend:
    cd frontend && npm run build

doctor-db:
    if [ -z "${DATABASE_URL:-}" ]; then echo "DATABASE_URL is not set."; exit 1; fi
    case "$DATABASE_URL" in postgres://*|postgresql://*) ;; *) echo "DATABASE_URL must start with postgres:// or postgresql:// (not https://)."; exit 1 ;; esac
    case "$DATABASE_URL" in \'*|*\' ) echo "Remove surrounding single quotes from DATABASE_URL in .env."; exit 1 ;; esac
    if ! printf '%s\n' "$DATABASE_URL" | grep -q 'sslmode=require'; then echo "Add ?sslmode=require to DATABASE_URL."; exit 1; fi
    printf '%s\n' "$DATABASE_URL" | sed -E 's#(://[^:]+:)[^@]+@#\1***@#'
    echo "DATABASE_URL format looks valid."

# Push local Supabase migrations to the configured remote database.
# Uses supabase/migrations and DATABASE_URL from .env.
migrate:
    if [ -z "${DATABASE_URL:-}" ]; then echo "DATABASE_URL is not set. Put a Postgres connection string in .env."; exit 1; fi
    case "$DATABASE_URL" in postgres://*|postgresql://*) ;; *) echo "DATABASE_URL must start with postgres:// or postgresql:// (not https://)."; exit 1 ;; esac
    supabase db push --db-url "$DATABASE_URL"

# Type-check frontend
check-frontend:
    cd frontend && npm run check

seed:
    if [ -z "${DATABASE_URL:-}" ]; then echo "DATABASE_URL is not set. Put a Postgres connection string in .env."; exit 1; fi
    case "$DATABASE_URL" in postgres://*|postgresql://*) ;; *) echo "DATABASE_URL must start with postgres:// or postgresql:// (not https://)."; exit 1 ;; esac
    PGCONNECT_TIMEOUT=5 psql "$DATABASE_URL" -v ON_ERROR_STOP=1 -f supabase/seed.sql

setup: migrate seed

smoke:
    #!/usr/bin/env bash
    set -euo pipefail
    BASE="${BASE:-http://localhost:3001}"
    # Assumes: `just backend` is running in another terminal.

    echo "Running smoke checks against $BASE..."

    status=$(curl -s -o /dev/null -w "%{http_code}" "$BASE/health" || true)
    if [ "$status" != "200" ]; then
      echo "FAIL: /health returned $status (is the backend running?)"
      exit 1
    fi
    echo "PASS: /health"

    leads=$(curl -sS "$BASE/api/leads?limit=50&days=30")
    leads_compact=$(printf '%s' "$leads" | tr -d '[:space:]')
    if [ "$leads_compact" = "[]" ]; then
      db_count=""
      if command -v psql >/dev/null 2>&1 && [ -n "${DATABASE_URL:-}" ]; then
        db_count=$(PGCONNECT_TIMEOUT=5 psql "$DATABASE_URL" -tA -c "SELECT count(*) FROM leads;" 2>/dev/null | tr -d '[:space:]' || true)
      fi
      if [ -n "$db_count" ] && [ "$db_count" != "0" ]; then
        echo "FAIL: /api/leads returned 0 leads, but DB has $db_count leads."
        echo "Hint: backend is likely running with a stale/different DATABASE_URL. Restart 'just backend'."
      else
        echo "FAIL: /api/leads returned 0 leads (run 'just seed' first)"
      fi
      exit 1
    fi
    echo "PASS: /api/leads (non-empty response)"

    lead_id=$(printf '%s' "$leads" | sed -n 's/.*"id":"\([0-9a-f-]\{36\}\)".*/\1/p' | head -n1)
    if [ -z "$lead_id" ]; then
      echo "FAIL: could not parse lead id from /api/leads response"
      exit 1
    fi
    status=$(curl -s -o /dev/null -w "%{http_code}" \
      -X PATCH "$BASE/api/leads/$lead_id/rate" \
      -H 'Content-Type: application/json' \
      -d '{"rating":"meh","notes":null}')
    if [ "$status" != "200" ]; then
      echo "FAIL: rating update returned HTTP $status for lead $lead_id"
      exit 1
    fi

    rated=$(curl -sS "$BASE/api/leads?rating=meh&limit=200&days=30")
    if ! printf '%s' "$rated" | grep -q "\"id\":\"$lead_id\""; then
      echo "FAIL: rating roundtrip — lead $lead_id not found in /api/leads?rating=meh"
      exit 1
    fi
    echo "PASS: rating roundtrip (lead $lead_id → meh)"

    echo ""
    echo "All smoke checks passed."
