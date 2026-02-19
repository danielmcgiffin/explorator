# Explorator (Lead Radar)

Internal lead radar for Quaestor. Ingests public signals, classifies against pain + partner taxonomy, surfaces ranked leads for Joe to review.

## Project structure

```
explorator/
├── backend/          Rust (axum) API server — port 3001
│   └── src/
│       ├── main.rs       Server entrypoint + router setup
│       ├── config.rs     YAML config loaders (signals.yaml, icp.yaml)
│       ├── models.rs     DB models (SourceDocument, Lead)
│       └── routes.rs     API routes (/api/leads, /api/leads/:id/rate, /api/stats)
├── frontend/         SvelteKit dashboard — port 5173
│   └── src/
│       ├── lib/
│       │   ├── api.ts    API client functions
│       │   └── types.ts  TypeScript types matching Rust models
│       └── routes/
│           └── +page.svelte  Main dashboard (track toggle + rating lanes)
├── config/
│   ├── signals.yaml  30 signals (18 buyer, 12 partner) — THE load-bearing config
│   └── icp.yaml      ICP definitions for both tracks
├── supabase/
│   ├── migrations/
│   │   └── 202602190001_initial.sql  source_documents + leads tables
│   └── seed.sql  demo data for local/dev resets
├── flake.nix         Nix devshell (Rust + Node)
└── justfile          Dev commands
```

## Dev commands

All commands run inside the nix devshell (direnv handles this automatically).

- `just backend` — run Rust API server
- `just frontend` — run SvelteKit dev server
- `just dev` — run both
- `just check` — cargo check
- `just check-frontend` — svelte-check
- `just smoke` — health + list + rating roundtrip checks (requires backend running)
- `just migrate` — push `supabase/migrations` to `DATABASE_URL` via Supabase CLI
- `just seed` — apply `supabase/seed.sql` directly via `psql` (idempotent)

## Architecture

- **Backend:** Rust/axum API talking to Supabase Postgres via sqlx
- **Frontend:** SvelteKit calling backend API, deployed to Vercel/Cloudflare free tier
- **DB:** Supabase free tier (Postgres)
- **LLM:** Claude Haiku for classification ($0.002/doc), hard cap $1/day
- **Config:** signals.yaml + icp.yaml drive classification — edit without redeploy

## Key conventions

- Two tracks: `buyer` and `partner` — always explicit, never mixed
- Scoring: signal (0-50) + fit (0-30) + reach (0-10) + recency (0-10) = total (0-100)
- Joe's ratings (good/bad/meh) are the training data — keep the 3 buttons frictionless
- Config-driven signals: weights + patterns in YAML, not hardcoded
- Conservative classification: false negatives > false positives

## Environment variables

Copy `.env.example` to `.env` and fill in:
- `DATABASE_URL` — Supabase Postgres connection string (include `?sslmode=require`)
- `ANTHROPIC_API_KEY` — for Haiku classification
- `REDDIT_CLIENT_ID` / `REDDIT_CLIENT_SECRET` — Reddit API
- `VITE_API_URL` — backend URL for frontend (default: http://localhost:3001)
- `WORKFLOW_WEBHOOK_BAD` / `WORKFLOW_WEBHOOK_MEH` / `WORKFLOW_WEBHOOK_GOOD` — optional webhooks fired on rating move
