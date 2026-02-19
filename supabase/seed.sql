-- truncate so seed is re-runnable; dev only, never run in prod
TRUNCATE leads, source_documents RESTART IDENTITY CASCADE;

-- buyer source documents
INSERT INTO source_documents (id, source_type, url, author, raw_text, content_hash, metadata, fetched_at)
VALUES
  ('11111111-1111-1111-1111-111111111111'::uuid, 'linkedin', 'https://www.linkedin.com/posts/fintech-cfo-automation', 'Sally CFO', 'CFO posts about automating accruals', 'hash-buyer-1', '{}'::jsonb, now() - interval '1 day'),
  ('22222222-2222-2222-2222-222222222222'::uuid, 'reddit', 'https://www.reddit.com/r/finance/comments/ops_bottleneck', NULL, 'Founder mentions operations running through them', 'hash-buyer-2', '{}'::jsonb, now() - interval '3 days'),
  ('33333333-3333-3333-3333-333333333333'::uuid, 'linkedin', 'https://www.linkedin.com/posts/ops-lead-scaling', 'Ravi Ops', 'Ops leader struggling with manual handoffs', 'hash-buyer-3', '{}'::jsonb, now() - interval '5 days'),
  ('44444444-4444-4444-4444-444444444444'::uuid, 'blog', 'https://newsletter.ops/automation-hold', 'Tara Founder', 'Story on docs graveyard', 'hash-buyer-4', '{}'::jsonb, now() - interval '8 days'),
  ('55555555-5555-5555-5555-555555555555'::uuid, 'reddit', 'https://www.reddit.com/r/entrepreneur/comments/scale_wall', NULL, 'Owner cant take more clients due to coordination tax', 'hash-buyer-5', '{}'::jsonb, now() - interval '10 days');

-- partner source documents
INSERT INTO source_documents (id, source_type, url, author, raw_text, content_hash, metadata, fetched_at)
VALUES
  ('66666666-6666-6666-6666-666666666666'::uuid, 'linkedin', 'https://www.linkedin.com/posts/fractional-cfo-network', 'Jordan Advisor', 'Looking to add referral partnerships', 'hash-partner-1', '{}'::jsonb, now() - interval '2 days'),
  ('77777777-7777-7777-7777-777777777777'::uuid, 'blog', 'https://opsconsulting.org/case-studies', 'Aya Consultant', 'Case study teases new delivery system', 'hash-partner-2', '{}'::jsonb, now() - interval '6 days'),
  ('88888888-8888-8888-8888-888888888888'::uuid, 'linkedin', 'https://www.linkedin.com/posts/partner-platform', 'Marco Partner', 'Mentions productizing delivery', 'hash-partner-3', '{}'::jsonb, now() - interval '12 days');

-- buyer leads
INSERT INTO leads (id, source_doc_id, track, company_name, person_name, person_role, contact_url,
  signals_matched, pain_tags, why_now, score_signal, score_fit, score_reach, score_recency,
  rating, notes, signal_date, created_at)
VALUES
  ('aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa'::uuid, '11111111-1111-1111-1111-111111111111'::uuid, 'buyer', 'Northwind Capital', 'Sally Helm', 'CFO', 'https://northwind.capital/contact',
    '[{"id":"tool_transition","confidence":0.92,"evidence_snippet":"CFO says accruals still manual"}]'::jsonb, ARRAY['tool_gap','shadow-ops'], 'CFO wants to replace spreadsheets with a bridge team', 40, 30, 10, 5,
    'good', 'Liked Quaestor demo', now()::date - 1, now() - interval '1 day'),
  ('bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb'::uuid, '22222222-2222-2222-2222-222222222222'::uuid, 'buyer', 'Greylock Labs', 'Anita Grey', 'Founder', 'https://linkedin.com/in/anitagrey',
    '[{"id":"founder_bottleneck","confidence":0.85,"evidence_snippet":"Everything runs through me"}]'::jsonb, ARRAY['founder_bottleneck','coordination_tax'], 'Founder owns every meeting and cant hire fast enough', 35, 25, 7, 5,
    'bad', 'Not ready for commitment', now()::date - 3, now() - interval '3 days'),
  ('cccccccc-cccc-4ccc-cccc-cccccccccccc'::uuid, '33333333-3333-3333-3333-333333333333'::uuid, 'buyer', 'Helix Digital', 'Ravi Singh', 'VP Ops', 'https://helix.digital/contact',
    '[{"id":"frankenstein_systems","confidence":0.76,"evidence_snippet":"Copy-paste between four systems"}]'::jsonb, ARRAY['frankenstein-systems','process_variance'], 'Manual handoffs breaking growth plan', 30, 28, 8, 6,
    'meh', 'Need playbook before internal approval', now()::date - 5, now() - interval '5 days'),
  ('dddddddd-dddd-4ddd-dddd-dddddddddddd'::uuid, '44444444-4444-4444-4444-444444444444'::uuid, 'buyer', 'Atlas Health', 'Tara Malik', 'Founder', 'https://atlas.health/about',
    '[{"id":"doc_graveyard","confidence":0.81,"evidence_snippet":"Docs rot between engagements"}]'::jsonb, ARRAY['doc_graveyard','onboarding_black_hole'], 'Founder documents fail every audit', 25, 22, 5, 3,
    NULL, NULL, now()::date - 8, now() - interval '8 days'),
  ('eeeeeeee-eeee-4eee-eeee-eeeeeeeeeeee'::uuid, '55555555-5555-5555-5555-555555555555'::uuid, 'buyer', 'Summit Venture', 'Lydia Park', 'COO', 'https://summit.vc/contact',
    '[{"id":"scaling_wall","confidence":0.69,"evidence_snippet":"Quality drops when we grow"}]'::jsonb, ARRAY['scaling-wall','coordination_tax'], 'Can’t onboard enough account managers', 20, 15, 4, 1,
    NULL, NULL, now()::date - 10, now() - interval '10 days');

-- partner leads
INSERT INTO leads (id, source_doc_id, track, company_name, person_name, person_role, contact_url,
  signals_matched, pain_tags, why_now, score_signal, score_fit, score_reach, score_recency,
  rating, notes, signal_date, created_at)
VALUES
  ('ffffffff-ffff-4fff-ffff-ffffffffffff'::uuid, '66666666-6666-6666-6666-666666666666'::uuid, 'partner', 'Fractional Edge', 'Jordan Cline', 'Fractional CFO', 'https://fractionaledge.co/jordan',
    '[{"id":"partner_self_id","confidence":0.88,"evidence_snippet":"Mentions referral partnerships"}]'::jsonb, ARRAY['heroic-ops'], 'Open to white-label partnerships', 33, 27, 6, 8,
    'good', 'Sent calendar invite', now()::date - 2, now() - interval '2 days'),
  ('99999999-9999-4999-9999-999999999999'::uuid, '77777777-7777-7777-7777-777777777777'::uuid, 'partner', 'Opex Collective', 'Aya Blue', 'Ops Consultant', 'https://opex.co/contact',
    '[{"id":"playbook_delivery","confidence":0.74,"evidence_snippet":"Playbook release"}]'::jsonb, ARRAY['heroic-ops','delivery-scaling'], 'Needs referral partner to productize playbooks', 31, 29, 7, 9,
    'meh', 'Testing Atlas build', now()::date - 6, now() - interval '6 days'),
  ('aaaaaaaa-bbbb-4ccc-dddd-eeeeeeeeffff'::uuid, '88888888-8888-8888-8888-888888888888'::uuid, 'partner', 'Praxis Ops', 'Marco Diaz', 'Consultant', 'https://praxisops.com',
    '[{"id":"offer_fit","confidence":0.7,"evidence_snippet":"Need a tool to leave behind"}]'::jsonb, ARRAY['offer_fit','tool_gap'], 'Looking to productize deliverables', 28, 24, 5, 5,
    'bad', 'Waiting on internal approval', now()::date - 12, now() - interval '12 days');
