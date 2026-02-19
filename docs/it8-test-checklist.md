# IT-8 Test Checklist

Use this file to test `IT-8` end-to-end without relying on chat scrollback.

## 1) Start backend on a clean port

In Terminal A:

```bash
nix develop
just doctor-db
just migrate
just seed
PORT=3011 just backend
```

Expected log includes:

```text
backend listening on 0.0.0.0:3011
```

## 2) Point test commands at that backend

In Terminal B:

```bash
BASE=http://localhost:3011
```

## 3) Health check

```bash
curl -sS "$BASE/health"
```

Expected:

```text
ok
```

## 4) Count leads before ingest

```bash
before=$(curl -sS "$BASE/api/leads?limit=200&days=365&min_score=0" | grep -o '"track"' | wc -l)
echo "before=$before"
```

## 5) Trigger ingest

```bash
curl -sS -X POST "$BASE/api/ingest"
sleep 2
```

Expected response:

```json
{"status":"accepted","message":"ingest started"}
```

## 6) Count leads after ingest

```bash
after=$(curl -sS "$BASE/api/leads?limit=200&days=365&min_score=0" | grep -o '"track"' | wc -l)
echo "after=$after delta=$((after-before))"
```

Expected:
- First run: `delta >= 1` (typically `3`)

## 7) Verify score components are populated

```bash
curl -sS "$BASE/api/leads?limit=5&days=1&min_score=0" \
| grep -Eo '"score_signal":[0-9]+,"score_fit":[0-9]+,"score_reach":[0-9]+,"score_recency":[0-9]+'
```

Expected:
- One or more lines printed
- New leads should show non-zero score components

## 8) Verify dedupe (run ingest again)

```bash
before2=$after
curl -sS -X POST "$BASE/api/ingest" >/dev/null
sleep 2
after2=$(curl -sS "$BASE/api/leads?limit=200&days=365&min_score=0" | grep -o '"track"' | wc -l)
echo "after2=$after2 delta2=$((after2-before2))"
```

Expected:
- `delta2=0` (same seed docs should not duplicate)

## 9) Quick failure guide

- `Address already in use (os error 98)`: use another port, e.g. `PORT=3012 just backend`, then set `BASE=http://localhost:3012`
- `psql: command not found`: run inside `nix develop`
- Health returns `000`: backend is not running at the `BASE` URL/port
