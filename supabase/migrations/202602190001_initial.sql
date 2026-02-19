create table source_documents (
  id            uuid primary key default gen_random_uuid(),
  source_type   text not null,
  url           text not null,
  author        text,
  raw_text      text not null,
  content_hash  text not null,
  metadata      jsonb default '{}',
  fetched_at    timestamptz default now(),
  unique(content_hash)
);

create table leads (
  id              uuid primary key default gen_random_uuid(),
  source_doc_id   uuid references source_documents(id),
  track           text not null,

  -- extracted
  company_name    text,
  person_name     text,
  person_role     text,
  contact_url     text,
  employee_est    int,
  industry_hint   text,
  location_hint   text,

  -- classified
  signals_matched jsonb not null,
  pain_tags       text[] default '{}',
  why_now         text not null,

  -- scored
  score_signal    int not null,
  score_fit       int not null,
  score_reach     int not null,
  score_recency   int not null,
  score_total     int generated always as
                    (score_signal + score_fit + score_reach + score_recency) stored,

  -- review
  rating          text,
  notes           text,
  outcome         text,

  signal_date     date,
  created_at      timestamptz default now()
);

create index idx_leads_track_score on leads (track, score_total desc);
create index idx_leads_rating on leads (rating) where rating is not null;
create index idx_leads_created on leads (created_at desc);
create index idx_source_docs_hash on source_documents (content_hash);
