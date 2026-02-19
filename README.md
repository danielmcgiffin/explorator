# Explorator Runbook

This README is for setup and verification by developers/operators who run the stack locally.
If Joe is only reviewing leads in the app, use `docs/joe-runbook.md` (no CLI required).

## Prerequisites

Recommended:
- Nix with flakes enabled
- direnv (optional, but recommended for auto-entering the dev shell)

Alternative (without Nix):
- Rust (stable)
- Node.js 20+
- `just`
- Supabase CLI
- PostgreSQL client (`psql`)

Enter the dev shell if needed:

```bash
nix develop
```

## Environment Setup

```bash
cp .env.example .env
```

Fill in `.env`:
- `DATABASE_URL`: Supabase Postgres URI (must start with `postgres://` or `postgresql://`, include `?sslmode=require`)
- `ANTHROPIC_API_KEY`
- `ANTHROPIC_MODEL` (default: `claude-3-5-haiku-latest`)
- `REDDIT_CLIENT_ID`
- `REDDIT_CLIENT_SECRET`
- `VITE_API_URL` (keep `http://localhost:3001` for local dev)
- `PORT` (default `3001`)
- `DAILY_SPEND_CAP_USD` (default `1.0`)
- `ESTIMATED_CLASSIFY_COST_USD` (default `0.002`)
- `INGEST_RUNNER_ENABLED` (`true`/`false`, default `false`)
- `INGEST_RUNNER_INTERVAL_SECS` (default `86400`)
- `INGEST_RUN_ON_STARTUP` (`true`/`false`, default `false`)
- Optional workflow hooks: `WORKFLOW_WEBHOOK_BAD`, `WORKFLOW_WEBHOOK_MEH`, `WORKFLOW_WEBHOOK_GOOD`

If you do not have `DATABASE_URL`, ask Danny. Do not create a second Supabase project.

## Database Setup

```bash
just doctor-db
just migrate
just seed
```

Or run both migration + seed in one command:

```bash
just setup
```

Notes:
- `just migrate` pushes SQL files from `supabase/migrations`.
- `just seed` runs `supabase/seed.sql` with `psql`.
- Both are safe to re-run in this dev workflow.

## Running The App

Run both services:

```bash
just dev
```

Or run separately:

```bash
just backend
just frontend
```

Expected URLs:
- Dashboard: `http://localhost:5173`
- API health: `http://localhost:3001/health`
- Leads API: `http://localhost:3001/api/leads`
- Source health API: `http://localhost:3001/api/ingest/health`

## Smoke Test

Keep backend running, then in another terminal:

```bash
just smoke
```

Expected output includes:
- `PASS: /health`
- `PASS: /api/leads`
- `PASS: rating roundtrip`
- `All smoke checks passed.`

## 5-Minute Manual Check

1. Open `http://localhost:5173`.
2. Confirm cards appear in the board lanes.
3. Move one card to `Yes`.
4. Move another card to `No`.
5. Refresh the page and confirm both moves persisted.
6. Run `just smoke` and confirm all checks pass.

## Troubleshooting

| Symptom | Fix |
| -- | -- |
| `DATABASE_URL is not set` | Ensure `.env` exists in repo root and contains `DATABASE_URL` |
| `DATABASE_URL must start with postgres://...` | Use the Postgres URI, not the Supabase HTTPS project URL |
| `Add ?sslmode=require to DATABASE_URL` | Append `?sslmode=require` to the URI |
| `password authentication failed` | Reset/copy the DB password from Supabase and update `.env` |
| `Address already in use (os error 98)` on backend start | Another backend is already running on port 3001; stop old process/terminal and restart |
| `FAIL: /health returned ...` in smoke test | Backend is not running; start `just backend` |
| `FAIL: /api/leads returned 0 leads` | Run `just seed`, then rerun smoke |
| `DB has leads but /api/leads returns 0` | Backend is using stale/wrong `DATABASE_URL`; restart backend after `.env` changes |
| `psql: command not found` | Run commands inside the Nix shell: `nix develop` |
| `cargo` or `node` command not found | Enter shell with `nix develop` |

## Useful Checks

```bash
just check
just check-frontend
```
